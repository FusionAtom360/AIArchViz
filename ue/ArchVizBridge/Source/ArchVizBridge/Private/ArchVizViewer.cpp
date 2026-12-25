// SPDX-License-Identifier: MIT

#include "ArchVizViewer.h"

#include "ArchVizViewerLights.h"

#include "ArchVizAssets.h"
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
#include "Engine/Engine.h"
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
	/** A door's slot, which is not one of scene.json's: its element's id after this. */
	const TCHAR* const DoorSlot = TEXT("door:");

	const ArchViz::FElement* FindElement(const ArchViz::FScene& Scene, const FString& Id)
	{
		return Scene.Elements.FindByPredicate([&](const ArchViz::FElement& E) { return E.Id == Id; });
	}

	/**
	 * A destroyed scene's textures and meshes keep their video memory until
	 * they are collected, which the engine does about once a minute: ask for
	 * it at the end of this frame (T-668).
	 */
	void FreeDestroyed()
	{
		if (GEngine)
		{
			GEngine->ForceGarbageCollection(true);
		}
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
				const ArchViz::FPlacedDoor* Door = Loaded.Doors.Find(Element.Id);
				for (int32 L = 0; Door && Slot.Face.IsEmpty() && L < Door->Meshes.Num(); ++L)
				{
					Loaded.Materials->Apply(*Door->Meshes[L], Slot.Selected);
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

	/**
	 * Every slot's selection, by slot id (Q-123), each with what the document
	 * had when it was chosen (T-637): a choice is only kept over a reload
	 * while the document says the same, so that is what the loaded one says.
	 */
	FString SelectionsJson(const ArchViz::FScene& Scene, const TMap<FString, FString>& FromDocument)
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
			// Not known while another folder is being loaded.
			if (const FString* Document = FromDocument.Find(Slot.Id))
			{
				Writer->WriteValue(TEXT("document"), *Document);
			}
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

struct AArchVizViewer::FPending
{
	/** The scene being made, under an actor beside the one on screen. */
	TWeakObjectPtr<AActor> Next;
	ArchViz::FLoadResult Loading;
	TUniquePtr<ArchViz::ISceneLoad> Load;
	/** The manifest as it was before the load; unset without one. */
	TOptional<TPair<FString, FDateTime>> Before;
	bool bAsReload = false;
};

void AArchVizViewer::BeginLoad(const FString& PackageDir, bool bAsReload)
{
	DropPending();
	Pending = MakeShared<FPending>();
	Pending->bAsReload = bAsReload;
	if (!bAsReload)
	{
		// A first load takes what the folder holds: there is no scene to keep.
		Dir = PackageDir;
		FromDocument.Empty();
	}
	Pending->Before = Manifest(Dir);
}

bool AArchVizViewer::StepLoad(FString& Error, bool* bStillWriting)
{
	if (bStillWriting)
	{
		*bStillWriting = false;
	}
	if (!Pending)
	{
		return true;
	}
	const auto Fail = [&]() {
		Failed = Error;
		DropPending();
		return false;
	};
	// A package whose manifest is missing or has moved is one being written
	// (T-666); without one when the waiting is over, it is damaged (T-642).
	const auto Writing = [&]() {
		Error = Manifest(Dir) ? TEXT("the package is still being written") : TEXT("manifest.sha256 is missing");
		if (bStillWriting)
		{
			*bStillWriting = true;
		}
		return Fail();
	};
	FPending& Load = *Pending;
	if (!Load.Load)
	{
		if (!Load.Before)
		{
			return Writing();
		}
		// The new scene is made beside the old one, which stays if it fails.
		AActor* Next = GetWorld()->SpawnActor<AActor>();
		Load.Next = Next;
		// Over a scene on screen the new one is made unseen (T-670).
		if (SceneOwner)
		{
			Next->SetActorHiddenInGame(true);
			Next->SetActorEnableCollision(false);
		}
		// A reload takes the unchanged files from the scene on screen (T-669).
		Load.Load = ArchViz::MakeBufferLoader()->Begin(
			Dir, *Next, Load.Loading, Load.bAsReload ? Result.Assets : nullptr);
	}
	const bool bStepped = Load.Load->Step(Error);
	if (bStepped && !Load.Load->Done())
	{
		return true;
	}
#if WITH_DEV_AUTOMATION_TESTS
	if (AfterRead)
	{
		AfterRead();
	}
#endif
	// Read while it was written, the files may be of two versions.
	const TOptional<TPair<FString, FDateTime>> After = Manifest(Dir);
	const bool bMoved = !After || After->Key != Load.Before->Key || After->Value != Load.Before->Value;
	if (bMoved && (Load.bAsReload || !bStepped))
	{
		return Writing();
	}
	if (!bStepped)
	{
		return Fail();
	}
	// Every file of a first load was as its manifest said, so it is taken
	// though the manifest has moved since, but none of it is kept for R.
	if (bMoved)
	{
		Load.Loading.Assets->Forget();
	}
	AActor* Next = Load.Next.Get();
	ArchViz::FLoadResult Loading = MoveTemp(Load.Loading);
	Pending.Reset();
	Adopt(*Next, MoveTemp(Loading));
	return true;
}

ArchViz::FLoadProgress AArchVizViewer::LoadProgress() const
{
	return Pending && Pending->Load ? Pending->Load->Progress() : ArchViz::FLoadProgress();
}

FString AArchVizViewer::LoadingName() const
{
	FString Name = Pending && Pending->Load ? Pending->Load->ProjectName() : Result.Scene.ProjectName;
	if (Name.IsEmpty())
	{
		FString Folder = Dir;
		FPaths::NormalizeDirectoryName(Folder);
		Name = FPaths::GetCleanFilename(Folder);
	}
	return Name;
}

void AArchVizViewer::DropPending()
{
	if (Pending && Pending->Next.IsValid())
	{
		ArchViz::DestroyScene(*Pending->Next);
		// What the load had read goes with it.
		Pending.Reset();
		FreeDestroyed();
	}
	Pending.Reset();
}

void AArchVizViewer::EndPlay(const EEndPlayReason::Type Reason)
{
	// The load holds objects of this world.
	Pending.Reset();
	Super::EndPlay(Reason);
}

bool AArchVizViewer::Open(const FString& PackageDir, FString& Error)
{
	BeginLoad(PackageDir);
	do
	{
		if (!StepLoad(Error))
		{
			return false;
		}
	} while (IsLoading());
	return true;
}

bool AArchVizViewer::Reload(FString& Error, bool* bStillWriting)
{
	BeginLoad(Dir, true);
	do
	{
		if (!StepLoad(Error, bStillWriting))
		{
			return false;
		}
	} while (IsLoading());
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
	// The look-at's boxes belong to the models that are going.
	Parts.Empty();
	if (SceneOwner)
	{
		ArchViz::DestroyScene(*SceneOwner);
	}
	const bool bReplaced = SceneOwner != nullptr;
	SceneOwner = &Next;
	ArchViz::ShowScene(Next);
	// Lets go of the old scene's materials, textures and meshes.
	Result = MoveTemp(Loading);
	if (bReplaced)
	{
		FreeDestroyed();
	}
	Failed.Empty();
	WrittenAt = IFileManager::Get().GetTimeStamp(*(Dir / TEXT("scene.json")));
	for (const ArchViz::FVariantSlot& Slot : Result.Scene.VariantSlots)
	{
		Show(Result, Slot);
	}
	EnsureSky();
	EnsureExposure();
	// The new package may have another site, north or default date.
	ApplyClock();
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

TArray<FString> AArchVizViewer::SlotsOf(const FString& ElementId, const FString* Face) const
{
	TArray<FString> Out;
	// E opens a door before it changes anything else of it.
	if (Result.Doors.Contains(ElementId))
	{
		Out.Add(DoorSlot + ElementId);
	}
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

ArchViz::FPrompt AArchVizViewer::Prompt(const FString& SlotId) const
{
	const ArchViz::FVariantSlot* Slot = Result.Scene.VariantSlots.FindByPredicate(
		[&](const ArchViz::FVariantSlot& S) { return S.Id == SlotId; });
	ArchViz::FPrompt Out;
	FString DoorId = SlotId;
	if (DoorId.RemoveFromStart(DoorSlot))
	{
		if (const ArchViz::FPlacedDoor* Door = Result.Doors.Find(DoorId))
		{
			Out.Label = TEXT("Door");
			Out.Value = Door->bOpen ? TEXT("open") : TEXT("closed");
		}
		return Out;
	}
	if (!Slot || Slot->Options.Num() < 2)
	{
		return Out;
	}
	if (Slot->Kind == TEXT("color_temperature"))
	{
		Out.Label = TEXT("Color temperature");
		Out.Value = FString::Printf(TEXT("%d K"), Slot->Kelvins.FindRef(Slot->Selected));
		return Out;
	}
	Out.Label = Slot->Kind == TEXT("lighting") ? TEXT("Lighting")
		: Slot->Kind == TEXT("model")          ? TEXT("Model")
											   : TEXT("Material");
	// A lighting preset is named (Q-147).
	const ArchViz::FLightingPreset* Preset =
		Slot->Kind == TEXT("lighting") ? FindPreset(Result.Scene, Slot->Selected) : nullptr;
	Out.Value = Preset ? Preset->Name
					   : FString::Printf(TEXT("option %d of %d"), Slot->Options.Find(Slot->Selected) + 1,
							 Slot->Options.Num());
	return Out;
}

bool AArchVizViewer::Cycle(const FString& SlotId, FString& Status, bool bOnlyThis)
{
	FString DoorId = SlotId;
	if (DoorId.RemoveFromStart(DoorSlot))
	{
		ArchViz::FPlacedDoor* Door = Result.Doors.Find(DoorId);
		if (Door)
		{
			Door->bOpen = !Door->bOpen;
		}
		return Door != nullptr;
	}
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
	return WriteSelections(Status);
}

bool AArchVizViewer::Select(const FString& SlotId, const FString& Option, FString& Status)
{
	ArchViz::FVariantSlot* Slot = Result.Scene.VariantSlots.FindByPredicate(
		[&](const ArchViz::FVariantSlot& S) { return S.Id == SlotId; });
	if (!Slot || Slot->Kind != TEXT("lighting") || !Slot->Options.Contains(Option))
	{
		return false;
	}
	Slot->Selected = Option;
	Show(Result, *Slot);
	return WriteSelections(Status);
}

bool AArchVizViewer::WriteSelections(FString& Status) const
{
	// Written aside and moved over, so a reader never finds half a file.
	const FString File = Dir / TEXT("selections.json");
	const FString Aside = File + TEXT(".tmp");
	if (!FFileHelper::SaveStringToFile(SelectionsJson(Result.Scene, FromDocument), *Aside,
			FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) ||
		!IFileManager::Get().Move(*File, *Aside))
	{
		FString Named = File;
		FPaths::MakePlatformFilename(Named);
		Status = FString::Printf(TEXT("cannot write %s"), *Named);
		return false;
	}
	return true;
}

FString AArchVizViewer::Describe(const FString& SlotId, const FString& ElementId) const
{
	if (SlotId.StartsWith(DoorSlot))
	{
		return TEXT("Door ") + Prompt(SlotId).Value;
	}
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
		Element->Label.IsEmpty() ? *Element->Kind : *Element->Title(), *What,
		Slot->Options.Find(Slot->Selected) + 1, Slot->Options.Num());
	// A lighting preset is named (Q-147).
	if (const ArchViz::FLightingPreset* Preset = Slot->Kind == TEXT("lighting") ? FindPreset(Result.Scene, Slot->Selected) : nullptr)
	{
		Out += TEXT(": ") + Preset->Name;
	}
	return Out;
}
