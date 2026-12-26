// SPDX-License-Identifier: MIT
// Model files as static meshes (T-517): a procedural mesh component cannot
// share its triangles, so each file is built once into a static mesh and its
// occurrences share it, and its materials, as instances.

#include "ArchVizModel.h"

#include "ArchVizAssets.h"
#include "ArchVizRuntime.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "MeshDescription.h"
#include "Misc/Paths.h"
#include "StaticMeshAttributes.h"
#include "StaticMeshResources.h"
#include "UObject/Package.h"

namespace ArchViz
{
	namespace
	{
		/** The package path of a texture a model names beside itself. */
		FString Beside(const FString& ModelPath, const FString& File)
		{
			return FPaths::GetPath(ModelPath) / File;
		}

		/** The textures a model names, by package path, and whether each is sRGB. */
		TArray<TPair<FString, bool>> TexturesOf(const FModel& Model, const FString& ModelPath)
		{
			TArray<TPair<FString, bool>> Out;
			for (const FModelMaterial& Material : Model.Materials)
			{
				const TPair<const FString*, bool> Named[] = { { &Material.BaseColorFile, true },
					{ &Material.NormalFile, false }, { &Material.MetallicRoughnessFile, false },
					{ &Material.OcclusionFile, false }, { &Material.EmissiveFile, true } };
				for (const TPair<const FString*, bool>& File : Named)
				{
					if (!File.Key->IsEmpty())
					{
						Out.Emplace(Beside(ModelPath, *File.Key), File.Value);
					}
				}
			}
			return Out;
		}

		/** A texture of a material: the file beside the model, read as `bSrgb`. */
		bool SetTexture(UMaterialInstanceDynamic& Material, const FString& ModelPath, const FString& File, bool bSrgb,
			const TCHAR* Texture, const TCHAR* Use, FAssetSet& Assets, FString& Error)
		{
			if (File.IsEmpty())
			{
				return true;
			}
			const FString Path = Beside(ModelPath, File);
			FString Why;
			UTexture2D* Read = Assets.Texture(Path, bSrgb, Why);
			if (!Read)
			{
				Error = FString::Printf(TEXT("%s: %s"), *Path, *Why);
				return false;
			}
			Material.SetTextureParameterValue(Texture, Read);
			Material.SetScalarParameterValue(Use, 1);
			return true;
		}

		/** The master material of a model material: the walls' own, or one that also glows or is see-through. */
		const TCHAR* MasterOf(const FModelMaterial& Material)
		{
			switch (Material.Alpha)
			{
			case EModelAlpha::Mask:
				return TEXT("M_ArchVizModelMasked");
			case EModelAlpha::Blend:
				return TEXT("M_ArchVizModelBlend");
			default:
				return Material.Glows() ? TEXT("M_ArchVizModel") : TEXT("M_ArchVizWorldAligned");
			}
		}

		/** What only the model masters have: the light given off and the alpha (T-630). */
		bool SetFinish(UMaterialInstanceDynamic& Material, const FString& ModelPath, const FModelMaterial& Source,
			FAssetSet& Assets, FString& Error)
		{
			Material.SetVectorParameterValue(TEXT("Emissive"), Source.Emissive);
			Material.SetScalarParameterValue(TEXT("Luminance"), Source.Glows() ? ModelEmissiveNits : 0);
			Material.SetScalarParameterValue(TEXT("UseEmissiveMap"), 0);
			Material.SetScalarParameterValue(TEXT("Opacity"), Source.BaseColor.A);
			Material.SetScalarParameterValue(TEXT("Cutoff"), Source.Cutoff);
			return SetTexture(Material, ModelPath, Source.EmissiveFile, true, TEXT("EmissiveTexture"),
				TEXT("UseEmissiveMap"), Assets, Error);
		}

		/** The master material showing a model material with the model's own texture coordinates. */
		UMaterialInstanceDynamic* MakeMaterial(const FString& ModelPath, const FModelMaterial& Source,
			FAssetSet& Assets, FString& Error)
		{
			const TCHAR* Master = MasterOf(Source);
			UMaterialInstanceDynamic* Material = MakeMasterInstance(*GetTransientPackage(), Master);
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
			if (!SetTexture(*Material, ModelPath, Source.BaseColorFile, true, TEXT("BaseColorTexture"),
					TEXT("UseBaseColorMap"), Assets, Error) ||
				!SetTexture(*Material, ModelPath, Source.NormalFile, false, TEXT("NormalTexture"),
					TEXT("UseNormalMap"), Assets, Error) ||
				!SetTexture(*Material, ModelPath, Source.MetallicRoughnessFile, false,
					TEXT("MetallicRoughnessTexture"), TEXT("UseMetallicRoughnessMap"), Assets, Error) ||
				!SetTexture(*Material, ModelPath, Source.OcclusionFile, false,
					TEXT("AmbientOcclusionTexture"), TEXT("UseAmbientOcclusionMap"), Assets, Error))
			{
				return nullptr;
			}
			if (FCString::Strcmp(Master, TEXT("M_ArchVizWorldAligned")) != 0 &&
				!SetFinish(*Material, ModelPath, Source, Assets, Error))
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
			if (Element.Door)
			{
				for (const FDoorLeafFile& Leaf : Element.Door->Leaves)
				{
					Paths.AddUnique(Leaf.Mesh);
				}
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

	bool FModelSet::Add(const FString& Path, FAssetSet& Assets, const TArray<FString>& GlassSlots, FString& Error)
	{
		const FModelSet* Before = Assets.ModelsBefore();
		const TSharedPtr<FEntry> Old =
			Before && Assets.Unchanged(Path) ? Before->Entries.FindRef(Path) : nullptr;
		TSharedPtr<FEntry> Entry = MakeShared<FEntry>();
		FString Why;
		if (Old)
		{
			Entry->Model = Old->Model;
		}
		else
		{
			Assets.CountRead(Path);
			TArray<uint8> Bytes;
			if (!Assets.ReadFile(Path, Bytes, Error))
			{
				return false;
			}
			if (!ReadModelGlb(Bytes, Entry->Model, Why))
			{
				Error = FString::Printf(TEXT("%s: %s"), *Path, *Why);
				return false;
			}
		}
		// Taken whole while its textures and its glass are what they were.
		if (Old && Old->GlassSlots == GlassSlots)
		{
			const TArray<TPair<FString, bool>> Named = TexturesOf(Old->Model, Path);
			if (!Named.ContainsByPredicate(
					[&](const TPair<FString, bool>& Texture) { return !Assets.Unchanged(Texture.Key); }))
			{
				// Each goes on to this load's set, for the load after it.
				for (const TPair<FString, bool>& Texture : Named)
				{
					if (!Assets.Texture(Texture.Key, Texture.Value, Why))
					{
						Error = FString::Printf(TEXT("%s: %s: %s"), *Path, *Texture.Key, *Why);
						return false;
					}
				}
				Entries.Add(Path, Old);
				return true;
			}
		}
		for (const FModelMaterial& Source : Entry->Model.Materials)
		{
			UMaterialInstanceDynamic* Material = MakeMaterial(Path, Source, Assets, Why);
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
		// Set here, before anything draws the mesh: a shared one is not changed.
		Entry->GlassSlots = GlassSlots;
		FStaticMeshRenderData* Data = Entry->Mesh->GetRenderData();
		for (int32 S = 0; Data && Data->LODResources.Num() > 0 && S < Entry->Model.Sections.Num(); ++S)
		{
			const FModelMaterial& Drawn = Entry->Model.Materials[Entry->Model.Sections[S].Material];
			// Neither glass nor a blended part shades what is behind it.
			if ((GlassSlots.Contains(Drawn.Name) || Drawn.Alpha == EModelAlpha::Blend) &&
				Data->LODResources[0].Sections.IsValidIndex(S))
			{
				Data->LODResources[0].Sections[S].bCastShadow = false;
			}
		}
		Entries.Add(Path, MoveTemp(Entry));
		return true;
	}

	bool FModelSet::Load(const FString& PackageDir, const FScene& Scene, TSharedPtr<FModelSet>& Out, FString& Error)
	{
		TSharedRef<FModelSet> Set = MakeShared<FModelSet>();
		FAssetSet Assets(PackageDir, nullptr);
		for (const FString& Path : Files(Scene))
		{
			if (!Set->Add(Path, Assets, {}, Error))
			{
				return false;
			}
		}
		Out = Set;
		return true;
	}

	const FModelSet::FEntry* FModelSet::Find(const FString& Path) const
	{
		const TSharedPtr<FEntry>* Found = Entries.Find(Path);
		return Found ? Found->Get() : nullptr;
	}

	const FModelSet::FEntry* FModelSet::FindByMesh(const UStaticMesh* Mesh) const
	{
		for (const TPair<FString, TSharedPtr<FEntry>>& Pair : Entries)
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
