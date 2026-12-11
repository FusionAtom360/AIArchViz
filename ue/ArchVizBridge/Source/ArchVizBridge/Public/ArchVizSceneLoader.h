// SPDX-License-Identifier: MIT
// The ingest interface (spec 12.1). Each ingest path of S-2 implements it.

#pragma once

#include "CoreMinimal.h"

class AActor;
class USceneComponent;

namespace ArchViz
{
	/** What a load made. The components belong to the owner actor. */
	struct FLoadResult
	{
		/** One component per fiducial, by name. */
		TMap<FString, USceneComponent*> Fiducials;
		/** One mesh component per element with a mesh, by element id. */
		TMap<FString, USceneComponent*> Elements;
	};

	class ISceneLoader
	{
	public:
		virtual ~ISceneLoader() = default;

		/** Loads the package folder under `Owner`, at the world origin. */
		virtual bool Load(const FString& PackageDir, AActor& Owner, FLoadResult& Out, FString& Error) = 0;
	};

	/** Path A: the package GLBs given to Datasmith Runtime (Q-121 1). */
	ARCHVIZBRIDGE_API TUniquePtr<ISceneLoader> MakeDatasmithLoader();

	/** Path B: static meshes made by the glTFRuntime plugin (Q-121 2). */
	ARCHVIZBRIDGE_API TUniquePtr<ISceneLoader> MakeGltfLoader();

	/** Path C: mesh components built from the GLB vertex and index buffers. */
	ARCHVIZBRIDGE_API TUniquePtr<ISceneLoader> MakeBufferLoader();
}
