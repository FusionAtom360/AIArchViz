// SPDX-License-Identifier: MIT
// The first-person player (spec 12.3, 12.6): walks with collision, and holds
// the keys of Q-123.

#pragma once

#include "ArchVizLoading.h"
#include "ArchVizOverlay.h"
#include "ArchVizSun.h"
#include "CoreMinimal.h"
#include "GameFramework/Character.h"

#include "ArchVizPawn.generated.h"

namespace ArchViz
{
	class FLightWatch;
}

class AArchVizViewer;
class SArchVizLoading;
class SArchVizMenu;
class SWidget;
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
	/**
	 * R: begins to load the package again, in steps, while the scene on screen
	 * stays (T-670). Nothing while one is under way.
	 */
	void ReloadScene();
	/**
	 * A frame of a reload: its next steps, or the wait for a package that was
	 * found being written.
	 */
	void UpdateReload(float DeltaSeconds);
	/** Whether a reload's steps are under way. */
	bool Reloading() const { return bReloading; }
	/** The progress of the reload to draw; null when there is none to draw. */
	const ArchViz::FScreen* GetReload() const { return bReloadShown ? &Reload : nullptr; }
	/** P: saves a screenshot under Saved/Screenshots. */
	void TakeScreenshot();

	/** Mouse movement while T is held: 0.5 degree a unit, a fifth of that slow. */
	void SunMouse(float Right, float Up, bool bSlow);
	/** Wheel clicks while T is held: a degree of elevation each. */
	void SunWheel(int32 Clicks);
	/** Backspace while T is held: the default sun. */
	void SunReset();
	/**
	 * T pressed and let go (T-603): a short one with nothing moved is a tap,
	 * which changes between the sun by direction and by date and time.
	 */
	void SunKeyDown();
	void SunKeyUp();
	/** The time T has been down, which decides whether it is a tap. */
	void SunKeyHeld(float DeltaSeconds);
	/** The menu's side of the same choice, and its sliders. */
	void SetSunMode(ArchViz::ESunMode Mode);
	void SetClock(int32 Day, double Minutes);
	/** Keeps the sun's line while T is held and for two seconds after. */
	void UpdateSunLine(bool bHeld, float DeltaSeconds);
	const FString& GetSunLine() const { return SunLine; }

	/** The line on screen for the last key; empty when there is nothing to say. */
	const FString& GetStatus() const { return Status; }

	/** What E would change in what is looked at; empty when nothing. */
	const ArchViz::FPrompt& GetPrompt() const { return Prompt; }

	ArchViz::EReticle Reticle() const;

	/** The line at the bottom center: the sun's while it shows, else the last key's. */
	ArchViz::FLine Line() const;

	/** Takes the last key's line away when its 3 s are over; an error stays. */
	void UpdateLine(float DeltaSeconds);

	FVector EyeLocation() const;

	/**
	 * Esc: the menu (T-601). While it is open, walking, looking and E stop and
	 * the mouse has a pointer; the world goes on.
	 */
	void SetMenuOpen(bool bOpen);
	bool MenuOpen() const { return bMenuOpen; }
	void OpenMenu() { SetMenuOpen(true); }
	/** The menu's widget; null while it is closed. */
	TSharedPtr<SWidget> GetMenu() const;

	/** The tab the menu opens on: the last used. */
	ArchViz::EMenuTab MenuTab() const { return Tab; }
	void SetMenuTab(ArchViz::EMenuTab InTab) { Tab = InTab; }

	/** What the last R in this opening of the menu gave; empty without one. */
	const ArchViz::FLine& ReloadResult() const { return Reloaded; }

	/** Turns the sun as T does, from the menu's sliders. */
	void SetSun(double Bearing, double Elevation);

	/** Picks a lighting preset from the menu; what E would write. */
	void PickLamps(const FString& SlotId, const FString& Preset);
	/** Why the last pick in this opening of the menu was not written; empty without one. */
	const FString& LampError() const { return LampsFailed; }

	/** The camera takes the field of view that is set. */
	void ApplyFieldOfView();

	/** "25 ms, 40 frames a second", of the last frames. */
	FString FrameText() const;

	virtual void BeginPlay() override;

	/**
	 * Puts the loading screen up (T-605): the viewer, which may be null
	 * without a folder, loads `Package` in steps, then the light settles
	 * behind the screen. Without a folder the screen says how to give one.
	 */
	void StartScreen(const FString& Package);

	/** One frame of the loading screen; nothing once it is gone. */
	void UpdateScreen(float DeltaSeconds);

	const ArchViz::FScreen& GetScreen() const { return Screen; }

	/** Whether the loading screen is up: nothing can be done behind it. */
	bool Waiting() const { return Screen.State != ArchViz::EScreen::Walking; }

	/** The loading screen's widget; null once it is gone. */
	TSharedPtr<SWidget> GetScreenWidget() const;

	/** How long a frame's share of the load is, in seconds; the probes make it zero, one step a frame. */
	double StepSeconds = 0.1;

	/** The same for a reload, shorter: the scene is walked in meanwhile. */
	double ReloadStepSeconds = 0.03;

	/** The longest the light is waited for, in seconds. */
	static constexpr float SettleLimit = 10;

	/**
	 * Takes the place of the renderer's luminance and exposure, for the tests;
	 * false when there is no reading.
	 */
	TFunction<bool(double& Luminance, double& Exposure)> LightReading;

	/** Closes the host, with no question. */
	void Quit();
	/** Takes the place of closing the host, for the tests. */
	TFunction<void()> OnQuit;

	virtual void EndPlay(const EEndPlayReason::Type Reason) override;

	virtual void SetupPlayerInputComponent(UInputComponent* Input) override;
	virtual void Tick(float DeltaSeconds) override;

private:
	/** Begins one try of a reload; a `bRetry` of a wait is drawn once it gets going. */
	void BeginReload(bool bRetry);
	/** Does steps of the reload until a frame is due. */
	void StepReload();
	/** The reload is over: its line is kept for the menu. */
	void EndReload();
	/** The menu's Project tab draws the reload, or no longer does. */
	void ShowReload(bool bShow);

	/** Loads the folder again after a load that failed (R on the loading screen). */
	void RetryLoad();
	/** Does steps of the load until a frame is due. */
	void StepScreenLoad(float DeltaSeconds);
	void Settle(float DeltaSeconds);
	/** Changes the loading screen's state, with what goes with it. */
	void SetScreenState(ArchViz::EScreen State);
	/** Takes the loading screen off and gives the keys back. */
	void RemoveScreen();

	/** Puts the menu on the screen or takes it off, and the mouse with it. */
	void ShowMenu(bool bShow);

	/** Shows a line for a key; an empty one only takes the last away. */
	void Say(const FString& Text, bool bError = false);

	/** The slots E can change through what is looked at. */
	TArray<FString> LookedAt(FString& Element, FString& Face) const;

	/** Picks the element looked at; false when it has no slot. */
	bool Focus(TArray<FString>& Slots);

	/** Turns the view, or the sun while T is held. */
	void Turn(float Value);
	void LookUp(float Value);
	/** Whether T is held, which gives the mouse, wheel and Backspace to the sun. */
	bool SunHeld() const;
	/** Whether T then takes the mouse: there is a sun, and something to set it by. */
	bool SunScrubs() const;
	/** The sun's line as things stand. */
	void WriteSunLine();

	UPROPERTY()
	TObjectPtr<UCameraComponent> Camera;

	UPROPERTY()
	TObjectPtr<AArchVizViewer> Viewer;

	FString Status;
	FString Focused;
	/** The face of the wall looked at; empty for anything else (T-584). */
	FString FocusedFace;
	ArchViz::FPrompt Prompt;
	bool bStatusError = false;
	/** Seconds the line of the last key stays, unless it is an error. */
	float StatusFor = 0;
	/** Whether T is held, and whether it turns a sun then. */
	bool bSunKey = false;
	bool bSunTurning = false;
	/** Whether a press of T may still be a tap, its seconds and the mouse moved. */
	bool bTapping = false;
	float SunKeyFor = 0;
	float SunMoved = 0;
	int32 Picked = 0;
	/** Seconds left to wait for a package being written; zero when not waiting. */
	float ReloadFor = 0;
	/** Seconds until the next try. */
	float ReloadIn = 0;
	/** Whether a try's steps are under way, and whether they are drawn. */
	bool bReloading = false;
	bool bReloadShown = false;
	/** Frames drawn before a reload's first step, so that the line shows it. */
	int32 ReloadFrames = 0;
	/** What a reload is at, in the loading screen's terms. */
	ArchViz::FScreen Reload;
	/** Seconds until the prompt is read again. */
	float PromptIn = 0;
	FString SunLine;
	/** Seconds the sun's line stays after T is let go. */
	float SunLineFor = 0;
	bool bMenuOpen = false;
	ArchViz::EMenuTab Tab = ArchViz::EMenuTab::Project;
	ArchViz::FLine Reloaded;
	FString LampsFailed;
	/** The time of a frame, smoothed. */
	double FrameSeconds = 1.0 / 60;
	ArchViz::FScreen Screen;
	ArchViz::FSteadiness Steadiness;
	TSharedPtr<SArchVizLoading> LoadingScreen;
	TSharedPtr<ArchViz::FLightWatch, ESPMode::ThreadSafe> LightWatch;
	/** Frames drawn before the next step, so that the screen shows it. */
	int32 ScreenFrames = 0;
	/** Seconds the light has been waited for. */
	float SettleFor = 0;
	/** When the first step of the load on screen began, in seconds. */
	double LoadBegan = 0;
	TSharedPtr<SArchVizMenu> Menu;
	/** What holds the menu on the viewport. */
	TSharedPtr<SWidget> OnScreen;
};
