// SPDX-License-Identifier: MIT

#include "ArchVizViewer.h"

#include "ArchVizViewerLights.h"

#include "ArchVizModel.h"
#include "ArchVizRuntime.h"
#include "Components/LightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/PrimitiveComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/VolumetricCloudComponent.h"
#include "Engine/DirectionalLight.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/SkyLight.h"
#include "Engine/World.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "HAL/FileManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "ProceduralMeshComponent.h"
#include "Serialization/JsonWriter.h"

namespace
{
	const ArchViz::FElement* FindElement(const ArchViz::FScene& Scene, const FString& Id)
	{
		return Scene.Elements.FindByPredicate([&](const ArchViz::FElement& E) { return E.Id == Id; });
	}

	/**
	 * A slot's owner is an element, or the type of occurrences (Q-123 4); a
	 * lighting slot of a space is reached through the floor and ceiling it
	 * lists (Q-147).
	 */
	bool Owns(const ArchViz::FVariantSlot& Slot, const ArchViz::FElement& Element)
	{
		if (Slot.Reach.Num() > 0)
		{
			return Slot.Reach.Contains(Element.Id);
		}
		return Slot.Owner == Element.Id || (!Element.ElementType.IsEmpty() && Slot.Owner == Element.ElementType);
	}

	const ArchViz::FLightingPreset* FindPreset(const ArchViz::FScene& Scene, const FString& Id)
	{
		return Scene.LightingPresets.FindByPredicate([&](const ArchViz::FLightingPreset& P) { return P.Id == Id; });
	}

	/**
	 * Recolors what a material slot owns, and swaps the mesh of what a model
	 * slot owns to the file of the selected option; a lighting slot sets
	 * the lights of the selected preset (Q-123, Q-147), a color temperature
	 * slot the color of its fixture (DEC-85). A model option the package has
	 * no file for leaves the mesh.
	 */
	void Show(const ArchViz::FLoadResult& Loaded, const ArchViz::FVariantSlot& Slot)
	{
		if (Slot.Kind == TEXT("lighting"))
		{
			ArchViz::ShowLighting(Loaded, Slot);
			return;
		}
		if (Slot.Kind == TEXT("color_temperature"))
		{
			ArchViz::ShowColorTemperature(Loaded, Slot.Owner);
			return;
		}
		const FString* File = Slot.Models.Find(Slot.Selected);
		const ArchViz::FModelSet::FEntry* Model =
			File && Loaded.Models ? Loaded.Models->Find(*File) : nullptr;
		for (const ArchViz::FElement& Element : Loaded.Scene.Elements)
		{
			if (!Owns(Slot, Element))
			{
				continue;
			}
			if (Slot.Kind == TEXT("material"))
			{
				UPrimitiveComponent* Mesh = Cast<UPrimitiveComponent>(Loaded.Elements.FindRef(Element.Id));
				if (Mesh && Slot.Face.IsEmpty())
				{
					Loaded.Materials->Apply(*Mesh, Slot.Selected);
				}
				const TArray<FString>* Faces = Mesh ? Loaded.Faces.Find(Element.Id) : nullptr;
				for (int32 S = 0; Faces && !Slot.Face.IsEmpty() && S < Faces->Num(); ++S)
				{
					// What is neither face is drawn like the left one (DEC-200).
					const FString& Face = (*Faces)[S];
					if ((Face.IsEmpty() ? TEXT("left") : *Face) == Slot.Face)
					{
						Loaded.Materials->ApplySection(*Mesh, S, Slot.Selected);
					}
				}
			}
			else if (UStaticMeshComponent* Mesh = Cast<UStaticMeshComponent>(Loaded.Elements.FindRef(Element.Id));
				Mesh && Model)
			{
				ArchViz::FModelSet::Show(*Mesh, *Model);
			}
		}
	}

	/**
	 * What changes when a package is written: its manifest's text and time,
	 * or unset while there is none (T-665).
	 */
	TOptional<TPair<FString, FDateTime>> Manifest(const FString& Dir)
	{
		const FString File = Dir / TEXT("manifest.sha256");
		FString Text;
		if (!FFileHelper::LoadFileToString(Text, *File))
		{
			return {};
		}
		return TPair<FString, FDateTime>(MoveTemp(Text), IFileManager::Get().GetTimeStamp(*File));
	}

	/** The distance squared to where the segment meets a model's triangles, or none. */
	TOptional<double> ModelHit(const UStaticMeshComponent& Mesh, const ArchViz::FModel& Model,
		const FVector& Start, const FVector& End)
	{
		const FTransform Place = Mesh.GetComponentTransform();
		TOptional<double> Best;
		for (const ArchViz::FModelSection& Section : Model.Sections)
		{
			for (int32 I = 0; I + 2 < Section.Indices.Num(); I += 3)
			{
				const auto Corner = [&](int32 K) { return Place.TransformPosition(Section.Positions[Section.Indices[I + K]]); };
				FVector At, Normal;
				if (FMath::SegmentTriangleIntersection(Start, End, Corner(0), Corner(1), Corner(2), At, Normal))
				{
					const double Distance = FVector::DistSquared(Start, At);
					if (!Best || Distance < *Best)
					{
						Best = Distance;
					}
				}
			}
		}
		return Best;
	}

	/** Every slot's selection, by slot id (Q-123). */
	FString SelectionsJson(const ArchViz::FScene& Scene)
	{
		FString Out;
		const TSharedRef<TJsonWriter<TCHAR, TCondensedJsonPrintPolicy<TCHAR>>> Writer =
			TJsonWriterFactory<TCHAR, TCondensedJsonPrintPolicy<TCHAR>>::Create(&Out);
		Writer->WriteObjectStart();
		Writer->WriteValue(TEXT("schema_version"), 1);
		Writer->WriteValue(TEXT("project"), Scene.ProjectId);
		Writer->WriteArrayStart(TEXT("selections"));
		for (const ArchViz::FVariantSlot& Slot : Scene.VariantSlots)
		{
			Writer->WriteObjectStart();
			Writer->WriteValue(TEXT("slot"), Slot.Id);
			Writer->WriteValue(TEXT("selected"), Slot.Selected);
			if (!Slot.Face.IsEmpty())
			{
				Writer->WriteValue(TEXT("face"), Slot.Face);
			}
			Writer->WriteObjectEnd();
		}
		Writer->WriteArrayEnd();
		Writer->WriteObjectEnd();
		Writer->Close();
		return Out;
	}
}

bool AArchVizViewer::Open(const FString& PackageDir, FString& Error)
{
	Dir = PackageDir;
	FromDocument.Empty();
	// A first load takes what the folder holds: there is no scene to keep.
	AActor* Next = GetWorld()->SpawnActor<AActor>();
	ArchViz::FLoadResult Loading;
	if (!ArchViz::MakeBufferLoader()->Load(Dir, *Next, Loading, Error))
	{
		ArchViz::DestroyScene(*Next);
		return false;
	}
	Adopt(*Next, MoveTemp(Loading));
	return true;
}

bool AArchVizViewer::Reload(FString& Error, bool* bStillWriting)
{
	const auto Writing = [&]() {
		Error = TEXT("the package is still being written");
		if (bStillWriting)
		{
			*bStillWriting = true;
		}
		return false;
	};
	if (bStillWriting)
	{
		*bStillWriting = false;
	}
	const TOptional<TPair<FString, FDateTime>> Before = Manifest(Dir);
	if (!Before)
	{
		return Writing();
	}
	// The new scene is made beside the old one, which stays if it fails.
	AActor* Next = GetWorld()->SpawnActor<AActor>();
	ArchViz::FLoadResult Loading;
	const bool bLoaded = ArchViz::MakeBufferLoader()->Load(Dir, *Next, Loading, Error);
#if WITH_DEV_AUTOMATION_TESTS
	if (AfterRead)
	{
		AfterRead();
	}
#endif
	// Read while it was written, the files may be of two versions.
	const TOptional<TPair<FString, FDateTime>> After = Manifest(Dir);
	const bool bChanged = !After || After->Key != Before->Key || After->Value != Before->Value;
	if (!bLoaded || bChanged)
	{
		ArchViz::DestroyScene(*Next);
		return bChanged ? Writing() : false;
	}
	Adopt(*Next, MoveTemp(Loading));
	return true;
}

void AArchVizViewer::Adopt(AActor& Next, ArchViz::FLoadResult&& Loading)
{
	TMap<FString, FString> Documents;
	for (ArchViz::FVariantSlot& Slot : Loading.Scene.VariantSlots)
	{
		Documents.Add(Slot.Id, Slot.Selected);
		const ArchViz::FVariantSlot* Old = Result.Scene.VariantSlots.FindByPredicate(
			[&](const ArchViz::FVariantSlot& S) { return S.Id == Slot.Id; });
		const FString* Last = FromDocument.Find(Slot.Id);
		// Chosen here with E, and the document has said nothing new since.
		if (Old && Last && Old->Selected != *Last && Slot.Selected == *Last &&
			Slot.Options.Contains(Old->Selected))
		{
			Slot.Selected = Old->Selected;
		}
	}
	FromDocument = MoveTemp(Documents);
	if (SceneOwner)
	{
		ArchViz::DestroyScene(*SceneOwner);
	}
	SceneOwner = &Next;
	Result = MoveTemp(Loading);
	for (const ArchViz::FVariantSlot& Slot : Result.Scene.VariantSlots)
	{
		Show(Result, Slot);
	}
	EnsureSky();
	EnsureExposure();
}

void AArchVizViewer::EnsureSky()
{
	if (Sky.Num() > 0 || FParse::Param(FCommandLine::Get(), TEXT("ArchVizNoSky")))
	{
		return;
	}
	// Engine defaults, as the default template has them; the sun feeds the
	// atmosphere and the sky light captures what the atmosphere draws.
	// The values are those of the template's actors, as copied from the
	// editor, but the sun's strength.
	ADirectionalLight* SunActor = GetWorld()->SpawnActor<ADirectionalLight>();
	UDirectionalLightComponent* SunLight = CastChecked<UDirectionalLightComponent>(SunActor->GetLightComponent());
	SunLight->SetMobility(EComponentMobility::Movable);
	SunLight->SetAtmosphereSunLight(true);
	// The sun's illuminance in lux above the atmosphere, which takes its
	// share by the sun's height: the lamps are in lumens (DEC-100, Q-165).
	SunLight->SetIntensity(120000);
	SunLight->SetUseTemperature(true);
	SunLight->SetLightSourceAngle(0.7357f);
	SunLight->SetDynamicShadowDistanceMovableLight(20000);
	SunLight->DistanceFieldShadowDistance = 30000;
	SunLight->bEnableLightShaftOcclusion = true;
	SunLight->bCastShadowsOnClouds = true;
	SunLight->bCastShadowsOnAtmosphere = true;
	SunLight->SetLightFunctionScale(FVector(4235.453613, 4235.453613, 4235.453613));
	SunLight->SetLightFunctionFadeDistance(77466.1875f);
	SunLight->SetLightFunctionDisabledBrightness(0.696f);
	AExponentialHeightFog* Fog =
		GetWorld()->SpawnActor<AExponentialHeightFog>(FVector(-5600, -50, -6850), FRotator::ZeroRotator);
	Fog->GetComponent()->SetFogDensity(0.0436f);
	ASkyLight* Light = GetWorld()->SpawnActor<ASkyLight>();
	Light->GetLightComponent()->SetMobility(EComponentMobility::Movable);
	// The setter, not the field: the field leaves the renderer's copy of the
	// light without real time capture, and the sky then lights nothing (T-580).
	Light->GetLightComponent()->SetRealTimeCapture(true);
	// The sun is the first of them: StartSun and SetSun turn it.
	Sky.Add(SunActor);
	StartSun();
	Sky.Add(GetWorld()->SpawnActor<ASkyAtmosphere>());
	Sky.Add(Light);
	Sky.Add(Fog);
	AVolumetricCloud* Cloud = GetWorld()->SpawnActor<AVolumetricCloud>();
	Cloud->FindComponentByClass<UVolumetricCloudComponent>()->SetReflectionViewSampleCountScale(0.104167f);
	Sky.Add(Cloud);
	for (AActor* Actor : Sky)
	{
		Actor->Tags.Add(TEXT("ArchVizSky"));
	}
}

FString AArchVizViewer::ElementAt(const FVector& Start, const FVector& End, FString* OutFace) const
{
	// Against the meshes drawn, not the collision, which doors and windows
	// have none of.
	FString Nearest;
	double Best = TNumericLimits<double>::Max();
	FString Face;
	for (const TPair<FString, USceneComponent*>& Pair : Result.Elements)
	{
		// A model file's element: the file's own triangles, placed.
		if (const UStaticMeshComponent* Model = Cast<UStaticMeshComponent>(Pair.Value))
		{
			const ArchViz::FModelSet::FEntry* Entry = Result.Models->FindByMesh(Model->GetStaticMesh());
			if (Entry && FMath::LineBoxIntersection(Model->Bounds.GetBox().ExpandBy(1), Start, End, End - Start))
			{
				const TOptional<double> Hit = ModelHit(*Model, Entry->Model, Start, End);
				if (Hit && (*Hit < Best || (*Hit == Best && Pair.Key < Nearest)))
				{
					Best = *Hit;
					Nearest = Pair.Key;
					Face.Reset();
				}
			}
			continue;
		}
		UProceduralMeshComponent* Mesh = Cast<UProceduralMeshComponent>(Pair.Value);
		if (!Mesh || !FMath::LineBoxIntersection(Mesh->Bounds.GetBox().ExpandBy(1), Start, End, End - Start))
		{
			continue;
		}
		const FVector Origin = Mesh->GetComponentLocation();
		for (int32 S = 0; S < Mesh->GetNumSections(); ++S)
		{
			const FProcMeshSection* Section = Mesh->GetProcMeshSection(S);
			for (int32 I = 0; Section && I + 2 < Section->ProcIndexBuffer.Num(); I += 3)
			{
				const auto Corner = [&](int32 K) {
					return Origin + Section->ProcVertexBuffer[Section->ProcIndexBuffer[I + K]].Position;
				};
				FVector At, Normal;
				if (FMath::SegmentTriangleIntersection(Start, End, Corner(0), Corner(1), Corner(2), At, Normal))
				{
					const double Distance = FVector::DistSquared(Start, At);
					// A tie goes to the lower id, so the answer never depends on order.
					if (Distance < Best || (Distance == Best && Pair.Key < Nearest))
					{
						Best = Distance;
						Nearest = Pair.Key;
						const TArray<FString>* Faces = Result.Faces.Find(Pair.Key);
						Face = Faces && Faces->IsValidIndex(S) ? (*Faces)[S] : FString();
					}
				}
			}
		}
	}
	if (OutFace)
	{
		*OutFace = Face;
	}
	return Nearest;
}

TArray<FString> AArchVizViewer::SlotsOf(const FString& ElementId, const FString* Face) const
{
	TArray<FString> Out;
	if (const ArchViz::FElement* Element = FindElement(Result.Scene, ElementId))
	{
		// The scene's slots are sorted by id.
		for (const ArchViz::FVariantSlot& Slot : Result.Scene.VariantSlots)
		{
			if (Owns(Slot, *Element) && (!Face || Slot.Face.IsEmpty() || Slot.Face == *Face))
			{
				Out.Add(Slot.Id);
			}
		}
	}
	return Out;
}

FString AArchVizViewer::Prompt(const FString& SlotId) const
{
	const ArchViz::FVariantSlot* Slot = Result.Scene.VariantSlots.FindByPredicate(
		[&](const ArchViz::FVariantSlot& S) { return S.Id == SlotId; });
	return Slot && Slot->Kind == TEXT("color_temperature") ? TEXT("E: color temperature") : TEXT("");
}

bool AArchVizViewer::Cycle(const FString& SlotId, FString& Status, bool bOnlyThis)
{
	const int32 Index = Result.Scene.VariantSlots.IndexOfByPredicate(
		[&](const ArchViz::FVariantSlot& S) { return S.Id == SlotId; });
	if (Index == INDEX_NONE)
	{
		return false;
	}
	ArchViz::FVariantSlot* Slot = &Result.Scene.VariantSlots[Index];
	Slot->Selected = Slot->Options[(Slot->Options.Find(Slot->Selected) + 1) % Slot->Options.Num()];
	if (Slot->Kind == TEXT("color_temperature"))
	{
		const int32 Count = ArchViz::SpreadColorTemperature(Result, Index, bOnlyThis);
		Status = FString::Printf(TEXT("Color temperature %d K, %d %s"), Slot->Kelvins.FindRef(Slot->Selected),
			Count, Count == 1 ? TEXT("light") : TEXT("lights"));
	}
	else
	{
		Show(Result, *Slot);
	}

	// Written aside and moved over, so a reader never finds half a file.
	const FString File = Dir / TEXT("selections.json");
	const FString Aside = File + TEXT(".tmp");
	if (!FFileHelper::SaveStringToFile(SelectionsJson(Result.Scene), *Aside,
			FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) ||
		!IFileManager::Get().Move(*File, *Aside))
	{
		Status = FString::Printf(TEXT("cannot write %s"), *File);
		return false;
	}
	return true;
}

FString AArchVizViewer::Describe(const FString& SlotId, const FString& ElementId) const
{
	const ArchViz::FVariantSlot* Slot = Result.Scene.VariantSlots.FindByPredicate(
		[&](const ArchViz::FVariantSlot& S) { return S.Id == SlotId; });
	const ArchViz::FElement* Element = FindElement(Result.Scene, ElementId);
	if (!Slot || !Element)
	{
		return FString();
	}
	// Doors, slabs and the like have no label: their kind names them.
	const FString What = Slot->Face.IsEmpty() ? Slot->Kind : Slot->Face + TEXT(" face ") + Slot->Kind;
	FString Out = FString::Printf(TEXT("%s %s option %d of %d"),
		Element->Label.IsEmpty() ? *Element->Kind : *Element->Label, *What,
		Slot->Options.Find(Slot->Selected) + 1, Slot->Options.Num());
	// A lighting preset is named (Q-147).
	if (const ArchViz::FLightingPreset* Preset = Slot->Kind == TEXT("lighting") ? FindPreset(Result.Scene, Slot->Selected) : nullptr)
	{
		Out += TEXT(": ") + Preset->Name;
	}
	return Out;
}
