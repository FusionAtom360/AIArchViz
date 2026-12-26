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
	AArchVizViewer();

	/**
	 * Loads the package folder; `Error` says why it cannot. Its files must be
	 * as manifest.sha256 says (T-642).
	 */
	bool Open(const FString& PackageDir, FString& Error);

	/**
	 * Loads the folder again; on failure the scene stays as it is. A folder
	 * whose manifest.sha256 is missing, or changes while it is read, is still
	 * being written (T-666): it fails and sets `bStillWriting`. A choice made
	 * with E is kept while the document's option of its slot is what it was at
	 * the last load.
	 */
	bool Reload(FString& Error, bool* bStillWriting = nullptr);

	/**
	 * Starts `Open` of the folder, to be done in steps (T-605); or, with
	 * `bAsReload`, what `Reload` does.
	 */
	void BeginLoad(const FString& PackageDir, bool bAsReload = false);

	/**
	 * Does the next step of the load begun. False when it failed, as `Open`
	 * and `Reload` fail; then, and when the scene is on screen, it is over.
	 */
	bool StepLoad(FString& Error, bool* bStillWriting = nullptr);

	/** Whether a load is begun and not over. */
	bool IsLoading() const { return Pending.IsValid(); }

	/** How far the load begun is. */
	ArchViz::FLoadProgress LoadProgress() const;

	/** The project's name once the load has read it, else the folder's. */
	FString LoadingName() const;

	virtual void EndPlay(const EEndPlayReason::Type Reason) override;
	virtual void Tick(float DeltaSeconds) override;

	/**
	 * Moves every door `Seconds` on toward open or closed, as each tick does
	 * (T-626). E on a door is `Cycle` of the first of its `SlotsOf`; what is
	 * open is not written and not kept over a reload.
	 */
	void MoveDoors(float Seconds);

#if WITH_DEV_AUTOMATION_TESTS
	/** Runs after a load has read the folder, before it looks at the manifest again. */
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

	/** Whether a ceiling or roof of the scene has lights that E switches (T-625). */
	bool HasLightSwitches() const { return Switches.Num() > 0; }

	/**
	 * The ids of the slots reached through an element (Q-123 4), sorted. With
	 * `Face`, a slot on a face of a wall is reached only through that face.
	 * First come the switches that are no slot of scene.json: a door, and the
	 * lights of a ceiling without presets.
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

	/** How the sun is set: by its direction, or by date and time (T-603). */
	ArchViz::ESunMode SunMode() const { return Mode; }

	/**
	 * Changes the mode. The clock starts at the site's default date, 12:00;
	 * going back to the direction leaves the sun where it is.
	 */
	void SetSunMode(ArchViz::ESunMode InMode);

	/** Whether the package on screen has a site, which the clock needs. */
	bool HasSite() const { return Result.Scene.Site.IsSet(); }

	/** The clock's day of the year and minutes after midnight; meaningful with a site. */
	int32 ClockDay() const { return Day; }
	double ClockMinutes() const { return Minutes; }

	/** Sets the clock and the sun with it: the day goes round the year, the time stops at midnight. */
	void SetClock(int32 InDay, double InMinutes);

	/** The default date, 12:00. */
	void ResetClock();

	/** The sun the clock gives, below the horizon as it is: bearing and elevation. */
	ArchViz::FSun ClockSun() const;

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

	/** Kept, as SunAt is, over a reload and not over a restart. */
	ArchViz::ESunMode Mode = ArchViz::ESunMode::Direction;
	int32 Day = 0;
	double Minutes = 720;
	/** Whether the clock has been set from a site since the mode was chosen. */
	bool bClockSet = false;

	/** Turns the sun to the clock's time, in that mode and with a site. */
	void ApplyClock();

	/** A load begun: what it makes, beside the scene on screen. */
	struct FPending;

	TSharedPtr<FPending> Pending;

	/** Takes away what a load that is not finished has made. */
	void DropPending();

	ArchViz::FLoadResult Result;
	/** The lights each ceiling or roof switches, by element id (T-625). */
	TMap<FString, TArray<FString>> Switches;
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
