// SPDX-License-Identifier: MIT
// The pawn's side of the loading screen (T-605): the statechart of
// docs/mockups/ue-overlay-flow.md, from the first frame to walking.

#include "ArchVizPawn.h"

#include "ArchVizLightWatch.h"
#include "ArchVizLoadingScreen.h"
#include "ArchVizViewer.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "Misc/Paths.h"

DEFINE_LOG_CATEGORY_STATIC(LogArchVizLoading, Log, All);

namespace
{
	/** How long R waits for a package being written, and between its tries, as while walking. */
	constexpr float RetryWait = 5;
	constexpr float RetryEvery = 0.25f;
}

using ArchViz::EScreen;

void AArchVizPawn::StartScreen(const FString& Package)
{
	// A reload under way goes with the scene it was beside.
	ReloadFor = 0;
	bReloading = bReloadShown = false;
	Screen = ArchViz::FScreen();
	Screen.Folder = Package;
	if (!Package.IsEmpty())
	{
		Screen.Folder = FPaths::ConvertRelativePathToFull(Package);
		FPaths::MakePlatformFilename(Screen.Folder);
	}
	const TWeakObjectPtr<AArchVizPawn> Self = this;
	LoadingScreen = SNew(SArchVizLoading)
		.OnReload([Self]() {
			if (Self.IsValid())
			{
				Self->RetryLoad();
			}
		})
		.OnQuit([Self]() {
			if (Self.IsValid())
			{
				Self->Quit();
			}
		});
	UGameViewportClient* Viewport = GetWorld() ? GetWorld()->GetGameViewport() : nullptr;
	if (Viewport)
	{
		Viewport->AddViewportWidgetContent(LoadingScreen.ToSharedRef(), 20);
	}
	if (Package.IsEmpty() || !Viewer)
	{
		SetScreenState(EScreen::NoPackage);
		return;
	}
	// A package still being written is waited for at the start too (T-642).
	ReloadFor = RetryWait;
	LoadBegan = 0;
	Viewer->BeginLoad(Package);
	Screen.Name = Viewer->LoadingName();
	SetScreenState(EScreen::Loading);
}

void AArchVizPawn::SetScreenState(EScreen State)
{
	Screen.State = State;
	// The first frame of a state is drawn before anything more is done.
	ScreenFrames = 1;
	UGameViewportClient* Viewport = GetWorld() ? GetWorld()->GetGameViewport() : nullptr;
	if (Viewport)
	{
		// The scene is drawn once it is whole.
		Viewport->bDisableWorldRendering = State != EScreen::Settling && State != EScreen::Walking;
	}
	if (LoadingScreen)
	{
		LoadingScreen->Show(Screen);
	}
	APlayerController* Player = Cast<APlayerController>(GetController());
	if (!Player || State == EScreen::Walking)
	{
		return;
	}
	const bool bButtons = State == EScreen::Failed || State == EScreen::NoPackage;
	Player->FlushPressedKeys();
	Player->SetShowMouseCursor(bButtons);
	FInputModeUIOnly Mode;
	Mode.SetWidgetToFocus(LoadingScreen);
	Player->SetInputMode(Mode);
}

void AArchVizPawn::UpdateScreen(float DeltaSeconds)
{
	if (ScreenFrames > 0)
	{
		--ScreenFrames;
		return;
	}
	if (Screen.State == EScreen::Loading)
	{
		StepScreenLoad(DeltaSeconds);
	}
	else if (Screen.State == EScreen::Settling)
	{
		Settle(DeltaSeconds);
	}
}

void AArchVizPawn::StepScreenLoad(float DeltaSeconds)
{
	if (!Viewer->IsLoading())
	{
		// A package still being written is waited for, as R does walking:
		// the wait is for the writer, so a try's own loading does not count.
		ReloadFor -= DeltaSeconds;
		ReloadIn -= DeltaSeconds;
		if (ReloadIn > 0 && ReloadFor > 0)
		{
			return;
		}
		Viewer->BeginLoad(Screen.Folder, true);
	}
	const double Began = FPlatformTime::Seconds();
	if (LoadBegan == 0)
	{
		LoadBegan = Began;
	}
	do
	{
		FString Error;
		bool bStillWriting = false;
		if (!Viewer->StepLoad(Error, &bStillWriting))
		{
			if (bStillWriting && ReloadFor > 0)
			{
				ReloadIn = RetryEvery;
				return;
			}
			ReloadFor = 0;
			UE_LOG(LogArchVizLoading, Error, TEXT("%s"), *Error);
			Screen.Error = Error;
			SetScreenState(EScreen::Failed);
			return;
		}
		if (!Viewer->IsLoading())
		{
			ReloadFor = 0;
			UE_LOG(LogArchVizLoading, Display, TEXT("Loaded %d elements and %d fiducials from %s in %.0f ms"),
				Viewer->Loaded().Elements.Num(), Viewer->Loaded().Fiducials.Num(), *Screen.Folder,
				(FPlatformTime::Seconds() - LoadBegan) * 1000);
			Screen.Name = Viewer->LoadingName();
			GoToStart();
			Steadiness = ArchViz::FSteadiness();
			SettleFor = 0;
			if (!LightReading && !LightWatch)
			{
				LightWatch = FSceneViewExtensions::NewExtension<ArchViz::FLightWatch>(GetWorld());
			}
			SetScreenState(EScreen::Settling);
			return;
		}
		const ArchViz::FLoadProgress Progress = Viewer->LoadProgress();
		Screen.bModels |= Progress.Step == ArchViz::ELoadStep::Models;
		const bool bNewPart = Progress.Step != Screen.Progress.Step;
		Screen.Progress = Progress;
		Screen.Name = Viewer->LoadingName();
		if (bNewPart)
		{
			// Each part is on screen before its first step.
			break;
		}
	} while (FPlatformTime::Seconds() - Began < StepSeconds);
	LoadingScreen->Show(Screen);
}

void AArchVizPawn::Settle(float DeltaSeconds)
{
	SettleFor += DeltaSeconds;
	double Luminance = 0, Exposure = 0;
	if (LightReading)
	{
		if (!LightReading(Luminance, Exposure))
		{
			Luminance = Exposure = 0;
		}
	}
	else if (LightWatch)
	{
		Luminance = LightWatch->Luminance();
		Exposure = LightWatch->Exposure();
	}
	Steadiness.Add(SettleFor, Luminance, Exposure);
	UE_LOG(LogArchVizLoading, Verbose, TEXT("settling %.3f s, luminance %.6g, exposure %.6g"), SettleFor, Luminance,
		Exposure);
	const bool bSteady = Steadiness.Steady();
	if (!bSteady && SettleFor < SettleLimit)
	{
		return;
	}
	UE_LOG(LogArchVizLoading, Display, TEXT("light %s after %.2f s"), bSteady ? TEXT("steady") : TEXT("not steady"),
		SettleFor);
	RemoveScreen();
}

void AArchVizPawn::RetryLoad()
{
	if (Screen.State != EScreen::Failed || !Viewer)
	{
		return;
	}
	ReloadFor = RetryWait;
	ReloadIn = 0;
	LoadBegan = 0;
	Screen.Progress = ArchViz::FLoadProgress();
	Screen.bModels = false;
	Screen.Error.Empty();
	// The folder's name again, until scene.json is read.
	Screen.Name = Viewer->LoadingName();
	SetScreenState(EScreen::Loading);
}

void AArchVizPawn::RemoveScreen()
{
	SetScreenState(EScreen::Walking);
	UGameViewportClient* Viewport = GetWorld() ? GetWorld()->GetGameViewport() : nullptr;
	if (Viewport && LoadingScreen)
	{
		Viewport->RemoveViewportWidgetContent(LoadingScreen.ToSharedRef());
	}
	LoadingScreen.Reset();
	LightWatch.Reset();
	if (APlayerController* Player = Cast<APlayerController>(GetController()))
	{
		Player->FlushPressedKeys();
		Player->SetShowMouseCursor(false);
		Player->SetInputMode(FInputModeGameOnly());
	}
	PromptIn = 0;
}

TSharedPtr<SWidget> AArchVizPawn::GetScreenWidget() const
{
	return LoadingScreen;
}
