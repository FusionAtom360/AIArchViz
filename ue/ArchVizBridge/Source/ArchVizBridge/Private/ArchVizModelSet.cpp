// SPDX-License-Identifier: MIT
// Model files as static meshes (T-517): a procedural mesh component cannot
// share its triangles, so each file is built once into a static mesh and its
// occurrences share it, and its materials, as instances.

#include "ArchVizModel.h"

#include "ArchVizRuntime.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "MeshDescription.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "StaticMeshAttributes.h"
#include "UObject/Package.h"

namespace ArchViz
{
	namespace
	{
		/** Textures read once per file and use, whichever material names them. */
		using FTextureCache = TMap<FString, TStrongObjectPtr<UTexture2D>>;

		/** A texture of a material: the file beside the model, read as `bSrgb`. */
		bool SetTexture(UMaterialInstanceDynamic& Material, const FString& PackageDir, const FString& ModelPath,
			const FString& File, bool bSrgb, const TCHAR* Texture, const TCHAR* Use, FTextureCache& Cache, FString& Error)
		{
			if (File.IsEmpty())
			{
				return true;
			}
			const FString Path = FPaths::GetPath(ModelPath) / File;
			const FString Key = FString::Printf(TEXT("%s|%d"), *Path, bSrgb ? 1 : 0);
			TStrongObjectPtr<UTexture2D>* Found = Cache.Find(Key);
			if (!Found)
			{
				FString Why;
				UTexture2D* Read = ReadPngTexture(PackageDir / Path, bSrgb, Why);
				if (!Read)
				{
					Error = FString::Printf(TEXT("%s: %s"), *Path, *Why);
					return false;
				}
				Found = &Cache.Add(Key, TStrongObjectPtr<UTexture2D>(Read));
			}
			Material.SetTextureParameterValue(Texture, Found->Get());
			Material.SetScalarParameterValue(Use, 1);
			return true;
		}

		/** The master material showing a model material with the model's own texture coordinates. */
		UMaterialInstanceDynamic* MakeMaterial(const FString& PackageDir, const FString& ModelPath,
			const FModelMaterial& Source, FTextureCache& Cache, FString& Error)
		{
			UMaterialInstanceDynamic* Material = MakeMasterInstance(*GetTransientPackage());
			if (!Material)
			{
				Error = TEXT("the master material is missing from this build");
				return nullptr;
			}
			Material->SetScalarParameterValue(TEXT("Checker"), 0);
			Material->SetScalarParameterValue(TEXT("UseMeshUV"), 1);
			Material->SetVectorParameterValue(TEXT("Color"), Source.BaseColor);
			Material->SetScalarParameterValue(TEXT("Roughness"), Source.Roughness);
			Material->SetScalarParameterValue(TEXT("Metallic"), Source.Metallic);
			if (!SetTexture(*Material, PackageDir, ModelPath, Source.BaseColorFile, true, TEXT("BaseColorTexture"),
					TEXT("UseBaseColorMap"), Cache, Error) ||
				!SetTexture(*Material, PackageDir, ModelPath, Source.NormalFile, false, TEXT("NormalTexture"),
					TEXT("UseNormalMap"), Cache, Error) ||
				!SetTexture(*Material, PackageDir, ModelPath, Source.MetallicRoughnessFile, false,
					TEXT("MetallicRoughnessTexture"), TEXT("UseMetallicRoughnessMap"), Cache, Error) ||
				!SetTexture(*Material, PackageDir, ModelPath, Source.OcclusionFile, false,
					TEXT("AmbientOcclusionTexture"), TEXT("UseAmbientOcclusionMap"), Cache, Error))
			{
				return nullptr;
			}
			return Material;
		}

		/** A tangent that is at right angles to `Normal`; the master material reads none. */
		FVector3f AnyTangent(const FVector& Normal)
		{
			const FVector Axis = FMath::Abs(Normal.Z) < 0.9 ? FVector::UpVector : FVector::ForwardVector;
			return FVector3f(FVector::CrossProduct(Axis, Normal).GetSafeNormal());
		}

		/** One polygon group per section, a vertex instance per triangle corner. */
		UStaticMesh* BuildMesh(const FModel& Model, const TArray<TStrongObjectPtr<UMaterialInterface>>& Materials)
		{
			FMeshDescription Description;
			FStaticMeshAttributes Attributes(Description);
			Attributes.Register();
			TVertexAttributesRef<FVector3f> Positions = Attributes.GetVertexPositions();
			TVertexInstanceAttributesRef<FVector3f> Normals = Attributes.GetVertexInstanceNormals();
			TVertexInstanceAttributesRef<FVector3f> Tangents = Attributes.GetVertexInstanceTangents();
			TVertexInstanceAttributesRef<float> Signs = Attributes.GetVertexInstanceBinormalSigns();
			TVertexInstanceAttributesRef<FVector2f> Uvs = Attributes.GetVertexInstanceUVs();
			TPolygonGroupAttributesRef<FName> Slots = Attributes.GetPolygonGroupMaterialSlotNames();
			Uvs.SetNumChannels(1);

			UStaticMesh* Mesh = NewObject<UStaticMesh>(GetTransientPackage(), NAME_None, RF_Transient);
			for (int32 S = 0; S < Model.Sections.Num(); ++S)
			{
				const FModelSection& Section = Model.Sections[S];
				const FName Slot(*FString::Printf(TEXT("Section%d"), S));
				const FPolygonGroupID Group = Description.CreatePolygonGroup();
				Slots[Group] = Slot;
				// Texture streaming asks every slot for its UV density, which only the
				// editor measures; these textures are not streamed, so any value will do.
				FStaticMaterial Material(Materials[Section.Material].Get(), Slot);
				Material.UVChannelData = FMeshUVChannelInfo(1.f);
				Mesh->GetStaticMaterials().Add(Material);
				TArray<FVertexID> Corners;
				for (const FVector& P : Section.Positions)
				{
					const FVertexID Vertex = Description.CreateVertex();
					Positions[Vertex] = FVector3f(P);
					Corners.Add(Vertex);
				}
				for (int32 I = 0; I + 2 < Section.Indices.Num(); I += 3)
				{
					FVertexInstanceID Instances[3];
					for (int32 K = 0; K < 3; ++K)
					{
						const int32 V = Section.Indices[I + K];
						Instances[K] = Description.CreateVertexInstance(Corners[V]);
						Normals[Instances[K]] = FVector3f(Section.Normals[V]);
						Tangents[Instances[K]] = AnyTangent(Section.Normals[V]);
						Signs[Instances[K]] = 1;
						Uvs.Set(Instances[K], 0, FVector2f(Section.Uvs[V]));
					}
					Description.CreatePolygon(Group, Instances);
				}
			}
			UStaticMesh::FBuildMeshDescriptionsParams Params;
			Params.bMarkPackageDirty = false;
			Params.bCommitMeshDescription = false;
			Params.bBuildSimpleCollision = false;
			Params.bFastBuild = true;
			Params.bAllowCpuAccess = true;
			Mesh->bAllowCPUAccess = true;
			if (!Mesh->BuildFromMeshDescriptions({ &Description }, Params))
			{
				return nullptr;
			}
			return Mesh;
		}
	}

	TArray<FString> FModelSet::Files(const FScene& Scene)
	{
		TArray<FString> Paths;
		for (const FElement& Element : Scene.Elements)
		{
			if (Element.Rotation >= 0 && !Element.Mesh.IsEmpty())
			{
				Paths.AddUnique(Element.Mesh);
			}
		}
		for (const FVariantSlot& Slot : Scene.VariantSlots)
		{
			if (Slot.Kind == TEXT("model"))
			{
				for (const TPair<FString, FString>& Option : Slot.Models)
				{
					Paths.AddUnique(Option.Value);
				}
			}
		}
		Paths.Sort();
		return Paths;
	}

	bool FModelSet::Add(const FString& PackageDir, const FString& Path, FString& Error)
	{
		TArray<uint8> Bytes;
		if (!FFileHelper::LoadFileToArray(Bytes, *(PackageDir / Path)))
		{
			Error = FString::Printf(TEXT("cannot read %s"), *Path);
			return false;
		}
		TUniquePtr<FEntry> Entry = MakeUnique<FEntry>();
		FString Why;
		if (!ReadModelGlb(Bytes, Entry->Model, Why))
		{
			Error = FString::Printf(TEXT("%s: %s"), *Path, *Why);
			return false;
		}
		for (const FModelMaterial& Source : Entry->Model.Materials)
		{
			UMaterialInstanceDynamic* Material = MakeMaterial(PackageDir, Path, Source, Textures, Why);
			if (!Material)
			{
				Error = FString::Printf(TEXT("%s: %s"), *Path, *Why);
				return false;
			}
			Entry->Materials.Add(TStrongObjectPtr<UMaterialInterface>(Material));
		}
		Entry->Mesh.Reset(BuildMesh(Entry->Model, Entry->Materials));
		if (!Entry->Mesh)
		{
			Error = FString::Printf(TEXT("%s: the engine cannot build a mesh from it"), *Path);
			return false;
		}
		Entries.Add(Path, MoveTemp(Entry));
		return true;
	}

	bool FModelSet::Load(const FString& PackageDir, const FScene& Scene, TSharedPtr<FModelSet>& Out, FString& Error)
	{
		TSharedRef<FModelSet> Set = MakeShared<FModelSet>();
		for (const FString& Path : Files(Scene))
		{
			if (!Set->Add(PackageDir, Path, Error))
			{
				return false;
			}
		}
		Out = Set;
		return true;
	}

	const FModelSet::FEntry* FModelSet::Find(const FString& Path) const
	{
		const TUniquePtr<FEntry>* Found = Entries.Find(Path);
		return Found ? Found->Get() : nullptr;
	}

	const FModelSet::FEntry* FModelSet::FindByMesh(const UStaticMesh* Mesh) const
	{
		for (const TPair<FString, TUniquePtr<FEntry>>& Pair : Entries)
		{
			if (Pair.Value->Mesh.Get() == Mesh)
			{
				return Pair.Value.Get();
			}
		}
		return nullptr;
	}

	void FModelSet::Show(UStaticMeshComponent& Component, const FEntry& Entry)
	{
		Component.SetStaticMesh(Entry.Mesh.Get());
		// One slot per section, in the order the mesh was built.
		for (int32 S = 0; S < Entry.Model.Sections.Num(); ++S)
		{
			Component.SetMaterial(S, Entry.Materials[Entry.Model.Sections[S].Material].Get());
		}
	}
}
