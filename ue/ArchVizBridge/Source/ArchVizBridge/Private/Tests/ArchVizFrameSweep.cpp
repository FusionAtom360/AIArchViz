// SPDX-License-Identifier: MIT
// Frame times of the running game at every bookmark of the package (T-582):
// standing still, then turning once round while stepping to and fro.
//
// `-ExecCmds="ArchViz.FrameSweep" -ArchVizFrameReport=<file>` writes one line
// a frame (view, phase, frame ms, GPU ms) and exits. It measures and judges
// nothing. It is a command and not an automation test, because the automation
// controller itself stalls the frames it would time.

#if !UE_BUILD_SHIPPING

#include "ArchVizPawn.h"
#include "ArchVizViewer.h"
#include "Containers/Ticker.h"
#include "DynamicRHI.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "UnrealClient.h"

namespace
{
	/** The first bookmark's wait, for loading and shader work to end. */
	constexpr double SweepWarmUp = 15;
	/** After a jump to a bookmark, for the exposure and Lumen to settle. */
	constexpr double SweepSettle = 5;
	constexpr double SweepStill = 8;
	/** One full turn. */
	constexpr double SweepTurn = 12;
	/** How far the eye steps to each side while turning, in cm. */
	constexpr double SweepStep = 30;

	struct FFrameSweep
	{
		FString Report;
		TArray<FString> Lines;
		int32 View = 0;
		double Since = 0;
		double LastFrame = 0;
		bool bShot = false;

		/** One frame; false when the report is written. */
		bool Tick()
		{
			const UWorld* World =
				GEngine && GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
			APlayerController* Player = World ? World->GetFirstPlayerController() : nullptr;
			AArchVizPawn* Pawn = Player ? Player->GetPawn<AArchVizPawn>() : nullptr;
			const double Now = FPlatformTime::Seconds();
			const double Delta = (Now - LastFrame) * 1000;
			LastFrame = Now;
			// The loading screen comes first (T-605).
			if (!Pawn || !Pawn->GetViewer() || Pawn->Waiting())
			{
				return true;
			}
			const TArray<ArchViz::FBookmark>& Marks = Pawn->GetViewer()->Loaded().Scene.Bookmarks;
			if (Since == 0)
			{
				if (!Marks.IsValidIndex(View))
				{
					FFileHelper::SaveStringArrayToFile(Lines, *Report);
					FPlatformMisc::RequestExit(false);
					return false;
				}
				Pawn->Stand(Marks[View].Eye, Marks[View].FloorZ, Marks[View].Yaw);
				Since = Now;
				bShot = false;
				return true;
			}
			const double Wait = View == 0 ? SweepWarmUp : SweepSettle;
			const double Waited = Now - Since;
			// The view's picture, taken early enough that writing it is not
			// timed.
			if (!bShot && Waited >= Wait - 3)
			{
				FScreenshotRequest::RequestScreenshot(
					FString::Printf(TEXT("%s-view%d.png"), *FPaths::ChangeExtension(Report, TEXT("")), View + 1), false,
					false);
				bShot = true;
			}
			if (Waited < Wait)
			{
				return true;
			}
			const bool bTurning = Waited >= Wait + SweepStill;
			Lines.Add(FString::Printf(TEXT("%d,%s,%.3f,%.3f"), View + 1, bTurning ? TEXT("turning") : TEXT("still"),
				Delta, FPlatformTime::ToMilliseconds(RHIGetGPUFrameCycles())));
			if (bTurning)
			{
				const double Part = (Waited - Wait - SweepStill) / SweepTurn;
				const ArchViz::FBookmark& Mark = Marks[View];
				const FVector Aside = FRotator(0, Mark.Yaw + 90, 0).Vector() * SweepStep * FMath::Sin(4 * UE_PI * Part);
				Pawn->Stand(Mark.Eye + Aside, Mark.FloorZ, Mark.Yaw + 360 * Part);
				if (Part >= 1)
				{
					++View;
					Since = 0;
				}
			}
			return true;
		}
	};

	FAutoConsoleCommand SweepCommand(TEXT("ArchViz.FrameSweep"),
		TEXT("Times the frames at every bookmark, writes -ArchVizFrameReport and exits (T-582)."),
		FConsoleCommandDelegate::CreateLambda([]() {
			const TSharedRef<FFrameSweep> Sweep = MakeShared<FFrameSweep>();
			if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizFrameReport="), Sweep->Report))
			{
				UE_LOG(LogTemp, Error, TEXT("ArchViz.FrameSweep needs -ArchVizFrameReport=<file>"));
				return;
			}
			FTSTicker::GetCoreTicker().AddTicker(
				FTickerDelegate::CreateLambda([Sweep](float) { return Sweep->Tick(); }));
		}));
}

#endif
