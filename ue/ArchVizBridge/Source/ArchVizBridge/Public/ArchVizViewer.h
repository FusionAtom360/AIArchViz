// SPDX-License-Identifier: MIT
// The loaded package a player looks around: look-at, variant cycling,
// selections.json and reload (spec 12.3, Q-123).

#pragma once

#include "ArchVizOverlay.h"
#include "ArchVizSceneLoader.h"
#include "ArchVizSun.h"
#include "CoreMinimal.h"
#include "GameFramework/Actor.h"

#include "ArchVizViewer.generated.h"

namespace ArchViz
{
	struct FModel;
}

UCLASS()
class ARCHVIZBRIDGE_API AArchVizViewer : public AActor
{
	GENERATED_BODY()

public:
	/** Loads the package folder; `Error` says why it cannot. */
	bool Open(const FString& PackageDir, FString& Error);

	/**
	 * Loads the folder again; on failure the scene stays as it is. A folder
	 * whose manifest.sha256 is missing, or changes while it is read, is still
	 * being written (T-666): it fails and sets `bStillWriting`. A choice made
	 * with E is kept while the document's option of its slot is what it was at
	 * the last load.
	 */
	bool Reload(FString& Error, bool* bStillWriting = nullptr);

#if WITH_DEV_AUTOMATION_TESTS
	/** Runs after a reload has read the folder, before it looks at the manifest again. */
	TFunction<void()> AfterRead;
#endif

	const ArchViz::FLoadResult& Loaded() const { return Result; }

	/** Whether a package has been loaded and is on screen. */
	bool HasScene() const { return SceneOwner != nullptr; }
	/** The package folder last asked for. */
	const FString& Folder() const { return Dir; }
	/** Why the last load or reload failed; empty after one that worked. */
	const FString& LoadError() const { return Failed; }
	/** When scene.json of the scene on screen was written, in UTC. */
	FDateTime Written() const { return WrittenAt; }

	/**
	 * The id of the element whose mesh the segment meets first, or empty.
	 * `OutFace` is the face of a wall it meets, "left" or "right", and empty
	 * for anything else (T-584).
	 */
	FString ElementAt(const FVector& Start, const FVector& End, FString* OutFace = nullptr) const;

	/**
	 * The ids of the slots reached through an element (Q-123 4), sorted. With
	 * `Face`, a slot on a face of a wall is reached only through that face.
	 */
	TArray<FString> SlotsOf(const FString& ElementId, const FString* Face = nullptr) const;

	/**
	 * Selects a slot's next option, shows it, and writes selections.json.
	 * `Status` is the line for the screen: why it failed, or the value and
	 * number of lights of a color temperature, which the slots of its group
	 * take too unless `bOnlyThis`; otherwise it is left empty.
	 */
	bool Cycle(const FString& SlotId, FString& Status, bool bOnlyThis = false);

	/**
	 * Selects a lighting slot's option, shows it and writes selections.json, as
	 * E would on its way to it (T-602). `Status` says why it failed.
	 */
	bool Select(const FString& SlotId, const FString& Option, FString& Status);

	/** What E would change in a slot, and its value now; empty for a slot with nothing to change. */
	ArchViz::FPrompt Prompt(const FString& SlotId) const;

	/** "<element> <kind> option 2 of 3". */
	FString Describe(const FString& SlotId, const FString& ElementId) const;

	/** False with `-ArchVizNoSky`: there is no sun to move. */
	bool HasSun() const;

	const ArchViz::FSun& Sun() const { return SunAt; }

	/** Turns the sun there, the bearing wrapped and the elevation clamped (T-565). */
	void SetSun(double Bearing, double Elevation);

private:
	/** Writes every slot's selection to selections.json; `Status` says why it cannot. */
	bool WriteSelections(FString& Status) const;

	/** Shows the scene `Loading` on `Next` in place of the one there is. */
	void Adopt(AActor& Next, ArchViz::FLoadResult&& Loading);

	/** The option scene.json selected for each slot at the last load, by slot id. */
	TMap<FString, FString> FromDocument;

	/** The template's sky, once, unless `-ArchVizNoSky` (T-405b, DEC-44). */
	void EnsureSky();

	/** Turns the new sun to `-ArchVizSun=<bearing>,<elevation>`, or the default. */
	void StartSun();

	/** The exposure and indirect light settings a scene with lamps needs (T-561). */
	void EnsureExposure();

	UPROPERTY()
	TObjectPtr<AActor> Exposure;

	UPROPERTY()
	TObjectPtr<AActor> SceneOwner;

	UPROPERTY()
	TArray<TObjectPtr<AActor>> Sky;

	/** Kept while the viewer is: over a reload, not over a restart. */
	ArchViz::FSun SunAt;

	ArchViz::FLoadResult Result;
	FString Dir;
	FString Failed;
	FDateTime WrittenAt;

	/**
	 * Boxes around each run of a model's triangles, section by section, made
	 * when a ray first reaches the model: a look-at skips the runs it misses
	 * (T-600).
	 */
	mutable TMap<const ArchViz::FModel*, TArray<TArray<FBox>>> Parts;
};
