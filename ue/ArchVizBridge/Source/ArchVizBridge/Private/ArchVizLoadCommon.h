// SPDX-License-Identifier: MIT
// The steps every ingest path takes besides making its meshes.

#pragma once

#include "ArchVizScenePackage.h"
#include "ArchVizSceneLoader.h"

class FJsonObject;
class ULocalLightComponent;

namespace ArchViz
{
	/** Reads a row of `lights`; false when it is incomplete or out of range. */
	bool ParseLight(const FJsonObject& Object, FLight& Out);

	/** Gives a spot its beam angle and a rect its size, before it is registered. */
	void ShapeLight(ULocalLightComponent& Component, const FLight& Light);

	/**
	 * Puts an emissive material on the lens or tubes of each light's catalog
	 * fixture and lights it as the light is; false when the material is missing
	 * from the build.
	 */
	bool MakeGlows(const FScene& Scene, const class FModelSet& Models,
		const TMap<FString, USceneComponent*>& Elements, TMap<FString, FGlow>& Out);

	/** Parses scene.json from the file's bytes, as the loader has checked them. */
	bool ReadSceneBytes(const TArray<uint8>& Bytes, FScene& Out, FString& Error);

	/** Reads and parses scene.json of the package folder. */
	bool ReadScene(const FString& PackageDir, FScene& Out, FString& Error);

	/** Adds `rotation` of the elements and `models` of the slots, which ParseScene leaves. */
	bool ParseModelFields(const FString& Json, FScene& Scene, FString& Error);

	/** Reads a material row's `transparency`, which only glass has (T-557). */
	bool ParseTransparency(const FJsonObject& Object, FMaterial& Out, FString& Error);

	/** A new instance of the glass master material showing `Material`; null when it is missing. */
	UMaterialInstanceDynamic* MakeGlassInstance(UObject& Outer, const FMaterial& Material);

	/** Turns each tilted element's mesh, collision and light about its pivot. */
	void ApplyTilts(const FScene& Scene, FLoadResult& Out);

	/** Places `Component` under the owner's root at a world position. */
	void Attach(AActor& Owner, USceneComponent& Component, const FVector& At);

	/**
	 * An actor for an element, at its translation, attached to `Owner` and
	 * tagged with the element's id.
	 */
	AActor* SpawnElementActor(AActor& Owner, const FElement& Element);

	/** Gives the owner a root and one component per fiducial. */
	void PlaceFiducials(AActor& Owner, const FScene& Scene, FLoadResult& Out);
}
