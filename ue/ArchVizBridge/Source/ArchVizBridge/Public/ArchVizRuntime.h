// SPDX-License-Identifier: MIT
// What every ingest path shares, so the S-2 spike compares only the meshes:
// collision from scene.json footprints (spec 12.1), physical lights (12.4)
// and a stand-in material swap (Q-121 3).

#pragma once

#include "CoreMinimal.h"

class AActor;
class ULightComponent;
class UPrimitiveComponent;
class USceneComponent;

namespace ArchViz
{
	struct FScene;

	/**
	 * One hidden collision component per element that has collision prisms,
	 * by element id: a triangle mesh of the prisms' faces, so a concave
	 * outline keeps its notch.
	 */
	ARCHVIZBRIDGE_API void AddCollision(AActor& Owner, const FScene& Scene,
		TMap<FString, UPrimitiveComponent*>& Out);

	/** One light component per light of the scene, by fixture id. */
	ARCHVIZBRIDGE_API void AddLights(AActor& Owner, const FScene& Scene,
		TMap<FString, ULightComponent*>& Out);

	/**
	 * Stops each light's own fixture casting shadows: the light sits on one of
	 * its faces, which would otherwise shadow it in ragged patches.
	 */
	ARCHVIZBRIDGE_API void StopFixtureShadows(const FScene& Scene,
		const TMap<FString, USceneComponent*>& Elements);

	/** A color that depends only on the material id; materials hold no values yet. */
	ARCHVIZBRIDGE_API FLinearColor StandInColor(const FString& MaterialId);

	/** Gives every section of a mesh component the material id's stand-in color. */
	ARCHVIZBRIDGE_API bool SetStandInMaterial(UPrimitiveComponent& Component, const FString& MaterialId);
}
