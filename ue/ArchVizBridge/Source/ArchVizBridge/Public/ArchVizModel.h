// SPDX-License-Identifier: MIT
// Imported models (T-517): the stored form of the Scene Package (spec 10.2,
// 11.3), a GLB with one primitive per material, read as it is. Nothing is
// derived from the model's parameters (spec 12.1).

#pragma once

#include "ArchVizScenePackage.h"
#include "CoreMinimal.h"
#include "Engine/Texture2D.h"
#include "UObject/StrongObjectPtr.h"

class UMaterialInterface;
class UStaticMesh;
class UStaticMeshComponent;

namespace ArchViz
{
	class FAssetSet;

	/** glTF's `alphaMode` (T-630). */
	enum class EModelAlpha : uint8
	{
		Opaque,
		/** Nothing is drawn where the alpha is below the cutoff. */
		Mask,
		/** What is behind shows through. */
		Blend,
	};

	/** The luminance of a model's emissive color at strength 1, cd/m2 (DEC-507). */
	constexpr float ModelEmissiveNits = 500;

	/** A material of a model file: glTF's metallic-roughness set. */
	struct FModelMaterial
	{
		/** The material's name in the file, a procedural model's slot; empty without one. */
		FString Name;
		/** The base color factor, linear; its alpha is the opacity of a mask or blend. */
		FLinearColor BaseColor = FLinearColor::White;
		float Roughness = 1;
		float Metallic = 1;
		/** Texture files beside the model, as the GLB names them; empty without one. */
		FString BaseColorFile;
		FString NormalFile;
		/** Roughness in green and metallic in blue, as glTF packs them. */
		FString MetallicRoughnessFile;
		FString OcclusionFile;
		/** The linear color given off, times its strength; black without one. */
		FLinearColor Emissive = FLinearColor::Black;
		FString EmissiveFile;
		EModelAlpha Alpha = EModelAlpha::Opaque;
		float Cutoff = 0.5f;

		bool Glows() const { return Emissive.R > 0 || Emissive.G > 0 || Emissive.B > 0; }
	};

	/** The triangles of one material, in UE centimeters, model-local. */
	struct FModelSection
	{
		TArray<FVector> Positions;
		TArray<FVector> Normals;
		TArray<FVector2D> Uvs;
		TArray<int32> Indices;
		/** Index into `FModel::Materials`. */
		int32 Material = 0;
	};

	struct FModel
	{
		TArray<FModelSection> Sections;
		TArray<FModelMaterial> Materials;
		/** Of every position: x width, y depth, z height. */
		FBox Bounds = FBox(ForceInit);
	};

	/**
	 * Reads a stored model: float positions, normals and one set of texture
	 * coordinates, uint32 indices, one primitive per material, no node
	 * transform and no extension but the emissive strength. glTF is (x, z, -y) in meters, so UE is
	 * (x, z, y) * 100. A file that is not in that form is an error.
	 */
	ARCHVIZBRIDGE_API bool ReadModelGlb(TConstArrayView<uint8> Bytes, FModel& Out, FString& Error);

	/** Every model file of a scene, each made once and shared by its occurrences. */
	class ARCHVIZBRIDGE_API FModelSet
	{
	public:
		FModelSet() = default;
		// Entries are owned once; an exported class would otherwise try to copy them.
		FModelSet(const FModelSet&) = delete;
		FModelSet& operator=(const FModelSet&) = delete;

		/** A model file as the engine draws it. */
		struct FEntry
		{
			FModel Model;
			TStrongObjectPtr<UStaticMesh> Mesh;
			/** One instance of the master material per section, shared by every user. */
			TArray<TStrongObjectPtr<UMaterialInterface>> Materials;
			/** The names of its materials whose sections are glass and cast no shadow (T-557). */
			TArray<FString> GlassSlots;
		};

		/**
		 * Reads and builds the file of every element with a rotation and of
		 * every option of a model slot. A file that is missing, outside the
		 * package or not a stored model fails the load and is named.
		 */
		static bool Load(const FString& PackageDir, const FScene& Scene, TSharedPtr<FModelSet>& Out, FString& Error);

		/** The files `Load` reads, in its order. */
		static TArray<FString> Files(const FScene& Scene);

		/**
		 * Reads and builds one of them, as `Load` does (T-605); `GlassSlots` are
		 * sorted. What `Assets` says is unchanged is taken from the models of
		 * the load before (T-669).
		 */
		bool Add(const FString& Path, FAssetSet& Assets, const TArray<FString>& GlassSlots, FString& Error);

		/** The entry of a package path; null for a file the scene does not use. */
		const FEntry* Find(const FString& Path) const;

		/** The entry whose static mesh this is; null for any other. */
		const FEntry* FindByMesh(const UStaticMesh* Mesh) const;

		/** Makes `Component` draw the entry: its mesh and its materials. */
		static void Show(UStaticMeshComponent& Component, const FEntry& Entry);

	private:
		/** An entry is shared with the next load while its files are unchanged, and never changed. */
		TMap<FString, TSharedPtr<FEntry>> Entries;
	};
}
