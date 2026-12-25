// SPDX-License-Identifier: MIT
// R while walking (T-666, T-670): the package is loaded again in steps, the
// scene on screen kept until the new one is whole, and a package still being
// written waited for.

#include "ArchVizPawn.h"

#include "ArchVizMenu.h"
#include "ArchVizViewer.h"

namespace
{
	/** How long R waits for a package being written, and between its tries. */
	constexpr float ReloadWait = 5;
	constexpr float ReloadEvery = 0.25f;
}

void AArchVizPawn::ReloadScene()
{
	if (Waiting())
	{
		// R on a load that failed; nothing while one is under way.
		RetryLoad();
		return;
	}
	if (!Viewer || bReloading)
	{
		return;
	}
	ReloadFor = ReloadWait;
	BeginReload(false);
}

void AArchVizPawn::BeginReload(bool bRetry)
{
	Viewer->BeginLoad(Viewer->Folder(), true);
	bReloading = true;
	Reload = ArchViz::FScreen();
	Reload.State = ArchViz::EScreen::Loading;
	if (bRetry)
	{
		// Nothing of it is drawn until it is past what made the last one wait.
		ReloadFrames = 0;
		StepReload();
		return;
	}
	Say(FString());
	Reloaded = ArchViz::FLine();
	ReloadFrames = 1;
	ShowReload(true);
}

void AArchVizPawn::ShowReload(bool bShow)
{
	if (bReloadShown == bShow)
	{
		return;
	}
	bReloadShown = bShow;
	if (Menu)
	{
		Menu->Refresh();
	}
}

void AArchVizPawn::StepReload()
{
	if (ReloadFrames > 0)
	{
		--ReloadFrames;
		return;
	}
	const double Began = FPlatformTime::Seconds();
	do
	{
		FString Error;
		bool bStillWriting = false;
		if (!Viewer->StepLoad(Error, &bStillWriting))
		{
			bReloading = false;
			if (bStillWriting && ReloadFor > 0)
			{
				ReloadIn = ReloadEvery;
				Say(TEXT("the package is being written, trying again"));
				ShowReload(false);
				return;
			}
			Say(FString::Printf(TEXT("not reloaded: %s"), *Error), true);
			EndReload();
			return;
		}
		if (!Viewer->IsLoading())
		{
			bReloading = false;
			Say(TEXT("reloaded"));
			UpdatePrompt();
			EndReload();
			return;
		}
		const ArchViz::FLoadProgress Progress = Viewer->LoadProgress();
		Reload.bModels |= Progress.Step == ArchViz::ELoadStep::Models;
		const bool bNewPart = Progress.Step != Reload.Progress.Step;
		Reload.Progress = Progress;
		if (!bReloadShown)
		{
			// A retry that got going.
			Say(FString());
			ShowReload(true);
			return;
		}
		if (bNewPart)
		{
			// Each part is on screen before its first step.
			return;
		}
	} while (FPlatformTime::Seconds() - Began < ReloadStepSeconds);
}

void AArchVizPawn::EndReload()
{
	ReloadFor = 0;
	bReloadShown = false;
	Reloaded = { Status, bStatusError };
	if (Menu)
	{
		Menu->Refresh();
	}
}

void AArchVizPawn::UpdateReload(float DeltaSeconds)
{
	if (!Viewer)
	{
		return;
	}
	if (bReloading)
	{
		// The wait is for the writer: a load's own time does not count.
		StepReload();
		return;
	}
	if (ReloadFor <= 0)
	{
		return;
	}
	ReloadFor -= DeltaSeconds;
	ReloadIn -= DeltaSeconds;
	if (ReloadFor <= 0 || ReloadIn <= 0)
	{
		BeginReload(true);
	}
}
