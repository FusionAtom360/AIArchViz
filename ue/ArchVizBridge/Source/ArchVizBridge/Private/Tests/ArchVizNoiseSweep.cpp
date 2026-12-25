// SPDX-License-Identifier: MIT
// Flicker and noise of the running game at every bookmark of the package
// (T-672): how much the picture changes from frame to frame while the eye
// stands still.
//
// `-ExecCmds="ArchViz.NoiseSweep" -ArchVizNoiseReport=<folder>` writes to the
// folder noise.csv (view, mean change of a pixel between captures, percentage
// of pixels whose brightness ranged over 8 and over 24 of 255) and, per view,
// a picture (-still), the range of each pixel times 8 (-range) and a picture
// taken while turning (-turning), then exits. It measures and judges nothing.

#if !UE_BUILD_SHIPPING

#include "ArchVizPawn.h"
#include "ArchVizViewer.h"
#include "Containers/Ticker.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "ImageUtils.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "UnrealClient.h"

namespace
{
	constexpr double NoiseWarmUp = 20;
	constexpr double NoiseSettle = 10;
	constexpr int32 NoiseCaptures = 8;
	/** Degrees a second while turning, and how long before the picture. */
	constexpr double NoiseTurn = 30;
	constexpr double NoiseTurning = 2;

	struct FNoiseSweep
	{
		FString Folder;
		TArray<FString> Lines;
		TArray<TArray<FColor>> Frames;
		FIntPoint Size = FIntPoint::ZeroValue;
		FDelegateHandle Captured;
		int32 View = 0;
		double Since = 0;
		double TurnSince = 0;
		bool bAsked = false;

		static double Brightness(const FColor& Color)
		{
			return 0.2126 * Color.R + 0.7152 * Color.G + 0.0722 * Color.B;
		}

		void Save(const TCHAR* Kind, TArray<FColor>& Pixels) const
		{
			for (FColor& Color : Pixels)
			{
				Color.A = 255;
			}
			FImageUtils::SaveImageByExtension(*(Folder / FString::Printf(TEXT("view%d-%s.png"), View + 1, Kind)),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
		}

		void Compare()
		{
			const int32 Count = Size.X * Size.Y;
			TArray<FColor> Range;
			Range.SetNumUninitialized(Count);
			double Change = 0;
			int32 Over8 = 0;
			int32 Over24 = 0;
			for (int32 At = 0; At < Count; ++At)
			{
				double Low = 255;
				double High = 0;
				double Last = Brightness(Frames[0][At]);
				for (const TArray<FColor>& Frame : Frames)
				{
					const double Now = Brightness(Frame[At]);
					Change += FMath::Abs(Now - Last);
					Last = Now;
					Low = FMath::Min(Low, Now);
					High = FMath::Max(High, Now);
				}
				Over8 += High - Low > 8;
				Over24 += High - Low > 24;
				const uint8 Shown = static_cast<uint8>(FMath::Min(255.0, 8 * (High - Low)));
				Range[At] = FColor(Shown, Shown, Shown);
			}
			Lines.Add(FString::Printf(TEXT("%d,%.4f,%.4f,%.4f"), View + 1, Change / Count / (Frames.Num() - 1),
				100.0 * Over8 / Count, 100.0 * Over24 / Count));
			Save(TEXT("range"), Range);
			Save(TEXT("still"), Frames.Last());
		}

		void Ask()
		{
			FScreenshotRequest::RequestScreenshot(false);
			bAsked = true;
		}

		/** One frame; false when the report is written. */
		bool Tick()
		{
			const UWorld* World =
				GEngine && GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
			APlayerController* Player = World ? World->GetFirstPlayerController() : nullptr;
			AArchVizPawn* Pawn = Player ? Player->GetPawn<AArchVizPawn>() : nullptr;
			if (!Pawn || !Pawn->GetViewer() || Pawn->Waiting())
			{
				return true;
			}
			const TArray<ArchViz::FBookmark>& Marks = Pawn->GetViewer()->Loaded().Scene.Bookmarks;
			const double Now = FPlatformTime::Seconds();
			if (Since == 0)
			{
				if (!Marks.IsValidIndex(View))
				{
					FFileHelper::SaveStringArrayToFile(Lines, *(Folder / TEXT("noise.csv")));
					UGameViewportClient::OnScreenshotCaptured().Remove(Captured);
					FPlatformMisc::RequestExit(false);
					return false;
				}
				Pawn->Stand(Marks[View].Eye, Marks[View].FloorZ, Marks[View].Yaw);
				Since = Now;
				TurnSince = 0;
				Frames.Reset();
				bAsked = false;
				return true;
			}
			if (Now - Since < (View == 0 ? NoiseWarmUp : NoiseSettle))
			{
				return true;
			}
			if (Frames.Num() < NoiseCaptures)
			{
				if (!bAsked)
				{
					Ask();
				}
				return true;
			}
			if (TurnSince == 0)
			{
				Compare();
				TurnSince = Now;
				bAsked = false;
				return true;
			}
			const ArchViz::FBookmark& Mark = Marks[View];
			Pawn->Stand(Mark.Eye, Mark.FloorZ, Mark.Yaw + NoiseTurn * (Now - TurnSince));
			if (Now - TurnSince >= NoiseTurning && !bAsked)
			{
				Ask();
			}
			return true;
		}

		void Take(int32 Width, int32 Height, const TArray<FColor>& Colors)
		{
			Size = FIntPoint(Width, Height);
			bAsked = false;
			if (Frames.Num() < NoiseCaptures)
			{
				Frames.Add(Colors);
				return;
			}
			TArray<FColor> Turning = Colors;
			Save(TEXT("turning"), Turning);
			++View;
			Since = 0;
		}
	};

	FAutoConsoleCommand NoiseCommand(TEXT("ArchViz.NoiseSweep"),
		TEXT("Measures flicker at every bookmark, writes -ArchVizNoiseReport and exits (T-672)."),
		FConsoleCommandDelegate::CreateLambda([]() {
			const TSharedRef<FNoiseSweep> Sweep = MakeShared<FNoiseSweep>();
			if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizNoiseReport="), Sweep->Folder))
			{
				UE_LOG(LogTemp, Error, TEXT("ArchViz.NoiseSweep needs -ArchVizNoiseReport=<folder>"));
				return;
			}
			Sweep->Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
				[Weak = TWeakPtr<FNoiseSweep>(Sweep)](int32 Width, int32 Height, const TArray<FColor>& Colors) {
					if (const TSharedPtr<FNoiseSweep> Kept = Weak.Pin())
					{
						Kept->Take(Width, Height, Colors);
					}
				});
			FTSTicker::GetCoreTicker().AddTicker(
				FTickerDelegate::CreateLambda([Sweep](float) { return Sweep->Tick(); }));
		}));
}

#endif
