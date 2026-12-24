// SPDX-License-Identifier: MIT
// The ingest interface (spec 12.1) and its one implementation (DEC-41).

#pragma once

#include "ArchVizScenePackage.h"
#include "CoreMinimal.h"

class AActor;
class ULightComponent;
class UMaterialInstanceDynamic;
class UPrimitiveComponent;
class USceneComponent;

namespace ArchViz
{
	/** A fixture's lens or tubes (T-561): its own materials, held by its mesh. */
	struct FGlow
	{
		TArray<UMaterialInstanceDynamic*> Materials;
		/** What gives off light, in square meters. */
		double Area = 0;
	};

	/**
	 * Shows the lens or tubes in the Kelvin's color at the luminance that gives
	 * off `Lumens`, or dark when not on.
	 */
	ARCHVIZBRIDGE_API void SetGlow(const FGlow& Glow, double Lumens, double Kelvin, bool bOn);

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
		/**
		 * For a mesh with faces, the face of each of its sections: "left",
		 * "right", or empty for what is neither (T-584). Others have no entry.
		 */
		TMap<FString, TArray<FString>> Faces;
		/** One collision component per element with prisms, by element id. */
		TMap<FString, UPrimitiveComponent*> Solids;
		/** One light component per light, by fixture id. */
		TMap<FString, ULightComponent*> Lights;
		/** One entry per catalog fixture with a light, by fixture id. */
		TMap<FString, FGlow> Glows;
		/** The lines of the Proposed list (spec 12.4), and each as text. */
		TArray<FProposedLine> ProposedLines;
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
