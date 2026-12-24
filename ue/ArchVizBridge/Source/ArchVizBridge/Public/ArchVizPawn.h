// SPDX-License-Identifier: MIT
// The first-person player (spec 12.3, 12.6): walks with collision, and holds
// the keys of Q-123.

#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Character.h"

#include "ArchVizPawn.generated.h"

class AArchVizViewer;
class UCameraComponent;

UCLASS()
class ARCHVIZBRIDGE_API AArchVizPawn : public ACharacter
{
	GENERATED_BODY()

public:
	AArchVizPawn();

	void SetViewer(AArchVizViewer* InViewer) { Viewer = InViewer; }
	const AArchVizViewer* GetViewer() const { return Viewer; }

	/** Puts the eye at `Eye`, over a floor at `FloorZ`, facing `Yaw`. */
	void Stand(const FVector& Eye, double FloorZ, double Yaw);

	/** The walk start of the package, or the world origin without one. */
	void GoToStart();

	/** Goes to the bookmark `Number`, 1 being the first by name. */
	bool GoToBookmark(int32 Number);

	/**
	 * E: cycles the picked slot of the element looked at. With Shift, a color
	 * temperature changes that light alone.
	 */
	void Interact();
	/** Reads again what the screen offers for the element looked at. */
	void UpdatePrompt();
	/** Q: picks the next slot of the element looked at. */
	void NextSlot();
	/** R: loads the package again. */
	void ReloadScene();
	/** Tries again, for a short time, a reload that found the package being written. */
	void UpdateReload(float DeltaSeconds);
	/** P: saves a screenshot under Saved/Screenshots. */
	void TakeScreenshot();

	/** Mouse movement while T is held: 0.5 degree a unit, a fifth of that slow. */
	void SunMouse(float Right, float Up, bool bSlow);
	/** Wheel clicks while T is held: a degree of elevation each. */
	void SunWheel(int32 Clicks);
	/** Backspace while T is held: the default sun. */
	void SunReset();
	/** Keeps the sun's line while T is held and for two seconds after. */
	void UpdateSunLine(bool bHeld, float DeltaSeconds);
	const FString& GetSunLine() const { return SunLine; }

	/** The line on screen for the last key; empty when there is nothing to say. */
	const FString& GetStatus() const { return Status; }

	/** The line on screen while a light with color temperatures is looked at. */
	const FString& GetPrompt() const { return Prompt; }

	FVector EyeLocation() const;

	virtual void SetupPlayerInputComponent(UInputComponent* Input) override;
	virtual void Tick(float DeltaSeconds) override;

private:
	/** One try of a reload; `bLast` gives up if the package is still being written. */
	void TryReload(bool bLast);

	/** Picks the element looked at; false when it has no slot. */
	bool Focus(TArray<FString>& Slots);

	/** Turns the view, or the sun while T is held. */
	void Turn(float Value);
	void LookUp(float Value);
	/** Whether T is held, which gives the mouse, wheel and Backspace to the sun. */
	bool SunHeld() const;

	UPROPERTY()
	TObjectPtr<UCameraComponent> Camera;

	UPROPERTY()
	TObjectPtr<AArchVizViewer> Viewer;

	FString Status;
	FString Focused;
	/** The face of the wall looked at; empty for anything else (T-584). */
	FString FocusedFace;
	FString Prompt;
	int32 Picked = 0;
	/** Seconds left to wait for a package being written; zero when not waiting. */
	float ReloadFor = 0;
	/** Seconds until the next try. */
	float ReloadIn = 0;
	/** Seconds until the prompt is read again. */
	float PromptIn = 0;
	FString SunLine;
	/** Seconds the sun's line stays after T is let go. */
	float SunLineFor = 0;
};
