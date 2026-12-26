// SPDX-License-Identifier: MIT
// What every ingest path shares, so the S-2 spike compares only the meshes:
// collision from scene.json footprints (spec 12.1), physical lights (12.4)
// and a stand-in material swap (Q-121 3).

#pragma once

#include "ArchVizScenePackage.h"
#include "CoreMinimal.h"
#include "Engine/Texture2D.h"
#include "UObject/StrongObjectPtr.h"

class AActor;
class ULightComponent;
class UMaterialInstanceDynamic;
class UPrimitiveComponent;
class USceneComponent;
class UTextureLightProfile;

namespace ArchViz
{
	struct FScene;

	/** The side of a master material tile until materials hold one (Q-122). */
	constexpr float TileSizeCm = 30.48f;

	/** One repeat when a textured material has no tile size: 2 ft, the catalog default. */
	constexpr double DefaultTileCm = 60.96;

	/** The index of refraction of every glass material (T-557). */
	constexpr float GlassIor = 1.52f;

	/**
	 * One hidden collision component per element that has collision prisms,
	 * by element id: a triangle mesh of the prisms' faces, so a concave
	 * outline keeps its notch. Each goes on the element's actor in `Actors`,
	 * or on `Owner` when it has none there.
	 */
	ARCHVIZBRIDGE_API void AddCollision(AActor& Owner, const FScene& Scene,
		TMap<FString, UPrimitiveComponent*>& Out, const TMap<FString, AActor*>& Actors = {});

	/**
	 * One light component per light of the scene, by fixture id, on the
	 * fixture's actor in `Actors`, or on `Owner` when it has none there. A
	 * light with a profile in `Profiles` is a point light shaped by it,
	 * whatever its kind (DEC-456).
	 */
	ARCHVIZBRIDGE_API void AddLights(AActor& Owner, const FScene& Scene,
		TMap<FString, ULightComponent*>& Out, const TMap<FString, AActor*>& Actors = {},
		const TMap<FString, UTextureLightProfile*>& Profiles = {});

	/**
	 * Stops each light's own fixture casting shadows: the light sits on one of
	 * its faces, which would otherwise shadow it in ragged patches.
	 */
	ARCHVIZBRIDGE_API void StopFixtureShadows(const FScene& Scene,
		const TMap<FString, USceneComponent*>& Elements);

	/**
	 * A color that depends only on the material id; materials hold no values
	 * yet. Gray for the empty id, of an element with no material slot.
	 */
	ARCHVIZBRIDGE_API FLinearColor StandInColor(const FString& MaterialId);

	/**
	 * Gives every section of a mesh component an instance of the world-aligned
	 * master material in the material id's stand-in color.
	 */
	ARCHVIZBRIDGE_API bool SetStandInMaterial(UPrimitiveComponent& Component, const FString& MaterialId);

	/**
	 * A new instance of the master material owned by `Outer`, every map off; null when it is missing.
	 * `Master` names one of the model materials built from the same graph (T-630).
	 */
	ARCHVIZBRIDGE_API UMaterialInstanceDynamic* MakeMasterInstance(
		UObject& Outer, const TCHAR* Master = TEXT("M_ArchVizWorldAligned"));

	/** A PNG file's bytes as a transient texture; null with `Why` when they cannot be. */
	ARCHVIZBRIDGE_API UTexture2D* MakePngTexture(const TArray<uint8>& Bytes, bool bSrgb, FString& Why);

	/**
	 * The scene's materials as the master material shows them (spec 12.4): the
	 * package's texture files read once, the tile size of scene.json, and the
	 * Proxy values for a material whose textures cannot be shown.
	 */
	class ARCHVIZBRIDGE_API FMaterialSet
	{
	public:
		/**
		 * Takes every texture file of the scene's materials from `Assets`, which
		 * reads what it does not have. A file that cannot be read leaves its
		 * material in Proxy form and adds a line to `Notes()`; a Generated
		 * material adds one too.
		 */
		static TSharedRef<FMaterialSet> Load(const FScene& Scene, class FAssetSet& Assets);

		/**
		 * The texture files `Load` takes, each with whether it is sRGB, so a
		 * load in steps can read them one a step before it (T-670).
		 */
		static TArray<TPair<FString, bool>> Textures(const FScene& Scene);

		/**
		 * Gives every section of `Component` an instance of the master material
		 * showing `MaterialId`. An id the scene has no row for takes its
		 * stand-in checker. False when the master material is missing.
		 */
		bool Apply(UPrimitiveComponent& Component, const FString& MaterialId) const;

		/**
		 * As `Apply`, for one section of `Component`; a glass material gives an
		 * instance of the glass master material. False for an id the scene has
		 * no row for, which leaves the section as it is.
		 */
		bool ApplyAt(UPrimitiveComponent& Component, int32 Section, const FString& MaterialId) const;

		/**
		 * As `ApplyAt`, for a section of a model file, such as a door's leaf: a
		 * textured material is laid out by the model's own texture coordinates,
		 * in meters, so it moves with the model (T-627).
		 */
		bool ApplyToModel(UPrimitiveComponent& Component, int32 Section, const FString& MaterialId) const;

		/**
		 * As `Apply`, for one section of `Component`: a wall's face (T-584).
		 * An id the scene has no row for takes its stand-in checker.
		 */
		bool ApplySection(UPrimitiveComponent& Component, int32 Section, const FString& MaterialId) const;

		/** Whether the scene's material `MaterialId` is glass. */
		bool IsGlass(const FString& MaterialId) const;

		/** Lines for the Proposed list (spec 12.4). */
		const TArray<FProposedLine>& Notes() const { return NoteLines; }

	private:
		struct FLook
		{
			FMaterial Material;
			/** Texture parameter name to texture, for the maps that were read. */
			TMap<FName, TStrongObjectPtr<UTexture2D>> Maps;
			/** Whether to show the maps; false for a Proxy. */
			bool bTextured = false;
		};

		/** A new instance showing `Look`, owned by `Outer`; null when its master material is missing. */
		static UMaterialInstanceDynamic* MakeInstance(UObject& Outer, const FLook& Look);

		TMap<FString, FLook> Looks;
		TArray<FProposedLine> NoteLines;
	};
}
