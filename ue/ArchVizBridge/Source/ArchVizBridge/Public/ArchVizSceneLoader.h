// SPDX-License-Identifier: MIT
// The ingest interface (spec 12.1) and its one implementation (DEC-41).

#pragma once

#include "ArchVizScenePackage.h"
#include "CoreMinimal.h"

class AActor;
class ULightComponent;
class UPrimitiveComponent;
class USceneComponent;

namespace ArchViz
{
	/**
	 * What a load made: the fiducials on the owner actor, and an actor per
	 * element, attached to it and tagged with the element's id, that holds the
	 * element's mesh, collision and light.
	 */
	struct FLoadResult
	{
		/** One component per fiducial, by name. */
		TMap<FString, USceneComponent*> Fiducials;
		/** One actor per element, by element id. */
		TMap<FString, AActor*> Actors;
		/** One mesh component per element with a mesh, by element id. */
		TMap<FString, USceneComponent*> Elements;
		/** One collision component per element with prisms, by element id. */
		TMap<FString, UPrimitiveComponent*> Solids;
		/** One light component per light, by fixture id. */
		TMap<FString, ULightComponent*> Lights;
		/** The lines of the on-screen Proposed list (spec 12.4). */
		TArray<FString> Proposed;
		/** The scene.json the load read. */
		FScene Scene;
		/** The scene's materials with their textures read; null before a load. */
		TSharedPtr<class FMaterialSet> Materials;
		/** The model files the scene draws, built once each; null before a load (T-517). */
		TSharedPtr<class FModelSet> Models;
	};

	/** Destroys `Owner` and every element actor a load attached to it. */
	ARCHVIZBRIDGE_API void DestroyScene(AActor& Owner);

	class ISceneLoader
	{
	public:
		virtual ~ISceneLoader() = default;

		/** Loads the package folder under `Owner`, at the world origin. */
		virtual bool Load(const FString& PackageDir, AActor& Owner, FLoadResult& Out, FString& Error) = 0;
	};

	/** Path C: mesh components built from the GLB vertex and index buffers. */
	ARCHVIZBRIDGE_API TUniquePtr<ISceneLoader> MakeBufferLoader();
}
