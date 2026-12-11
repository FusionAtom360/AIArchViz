// SPDX-License-Identifier: MIT
// The steps every ingest path takes besides making its meshes.

#pragma once

#include "ArchVizScenePackage.h"
#include "ArchVizSceneLoader.h"

namespace ArchViz
{
	/** Reads and parses scene.json of the package folder. */
	bool ReadScene(const FString& PackageDir, FScene& Out, FString& Error);

	/** Places `Component` under the owner's root at a world position. */
	void Attach(AActor& Owner, USceneComponent& Component, const FVector& At);

	/** Gives the owner a root and one component per fiducial. */
	void PlaceFiducials(AActor& Owner, const FScene& Scene, FLoadResult& Out);
}
