// SPDX-License-Identifier: MIT
// The exposure of the running game (T-581): a wall of a room reads the same
// whether a window is in the view or not, and what is outdoors and what is
// indoors can both be seen through that window, under a high, a default, a
// low, a set and a night sun, with the lamps on and off. Every view's
// exposure stays where the cached light holds it.
//
// It needs `-game -RenderOffscreen`, the room of T-565 as
// `-ArchVizPackage=<dir>` and `-ArchVizExposureShots=<dir>`, which
// `cargo test -p archviz-xtask -- --ignored ue_exposure_probe` gives.
// Otherwise it does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizViewer.h"
#include "ArchVizWaitForWalking.h"
#include "ArchVizProbeQuality.h"
#include "ArchVizProbeQuality.h"
#include "AssetCompilingManager.h"
#include "Camera/CameraActor.h"
#include "Camera/CameraComponent.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/LocalPlayer.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "ImageUtils.h"
#include "Misc/AutomationTest.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "SceneManagement.h"
#include "SceneView.h"
#include "UnrealClient.h"

namespace
{
	/** Time for Lumen, the sky capture and the exposure to settle on a change. */
	constexpr double ExposureSettle = 8;

	/** The most the wall's two readings differ by, of 255 (DEC-101). */
	constexpr double WallBound = 25;

	/** A point of the plan in feet; the world's Y is the document's south. */
	FVector PlanFeet(double X, double Y, double Z)
	{
		return FVector(X, -Y, Z) * 30.48;
	}

	struct FCondition
	{
		const TCHAR* Name;
		double Bearing, Elevation;
		bool bLamps;
	};

	const FCondition Conditions[] = {
		{ TEXT("high-on"), 290, 55, true },
		{ TEXT("default-on"), 313.731944, 16.285559, true },
		{ TEXT("low-on"), 290, 3, true },
		{ TEXT("below-on"), 290, -4, true },
		{ TEXT("high-off"), 290, 55, false },
		{ TEXT("default-off"), 313.731944, 16.285559, false },
		{ TEXT("low-off"), 290, 3, false },
		{ TEXT("below-off"), 290, -4, false },
		// Night: the lowest the exposure goes (DEC-102).
		{ TEXT("night-on"), 290, -18, true },
		{ TEXT("night-off"), 290, -18, false },
	};

	struct FView
	{
		const TCHAR* Name;
		FVector Point;
		FVector From;
		/** Whether the west window's middle is on the screen. */
		bool bSeesWindow;
	};

	enum EView
	{
		WallWithWindow,
		WallWithoutWindow,
		PaneFromInside,
		PaneFromOutside,
		OuterWall,
		ViewCount
	};

	const FView Views[ViewCount] = {
		// One spot of the north wall, from the two sides of the north arm.
		{ TEXT("wall-window"), PlanFeet(4, 14.75, 4.5), PlanFeet(7.5, 10, 5.5), true },
		{ TEXT("wall-nowindow"), PlanFeet(4, 14.75, 4.5), PlanFeet(2, 10, 5.5), false },
		// Out through a pane of the west window, and in through it.
		{ TEXT("pane-inside"), PlanFeet(0, 11, 4.6), PlanFeet(6, 11, 4.2), true },
		{ TEXT("pane-outside"), PlanFeet(0, 11, 4.2), PlanFeet(-7, 11, 5.5), true },
		// The west wall's outer face, which the western sun reaches.
		{ TEXT("outer-wall"), PlanFeet(-0.25, 4, 5), PlanFeet(-10, 4, 5.5), false },
	};

	class FReadExposure final : public IAutomationLatentCommand
	{
	public:
		FReadExposure(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots)
			: Test(InTest), World(&InWorld), Shots(InShots)
		{
		}

		virtual ~FReadExposure() override
		{
			UGameViewportClient::OnScreenshotCaptured().Remove(Captured);
		}

		virtual bool Update() override
		{
			APlayerController* Player = World.IsValid() ? World->GetFirstPlayerController() : nullptr;
			TActorIterator<AArchVizViewer> Found(World.Get());
			if (!Player || !Found)
			{
				Test.AddError(TEXT("no player or viewer"));
				return true;
			}
			if (!Camera.IsValid())
			{
				Start(*Player, **Found);
				return false;
			}
			const double Waited = FPlatformTime::Seconds() - Since;
			if (Waited < ExposureSettle)
			{
				return false;
			}
			if (!bAsked)
			{
				Pixels.Reset();
				FScreenshotRequest::RequestScreenshot(false);
				bAsked = true;
				return false;
			}
			if (Pixels.IsEmpty())
			{
				if (Waited < 5 * ExposureSettle)
				{
					return false;
				}
				Test.AddError(TEXT("no screenshot"));
				return true;
			}
			Read(*Player);
			if (++View == ViewCount)
			{
				Judge();
				View = 0;
				if (++Condition == UE_ARRAY_COUNT(Conditions))
				{
					return true;
				}
			}
			Look(*Player, **Found);
			return false;
		}

	private:
		void Start(APlayerController& Player, AArchVizViewer& Viewer)
		{
			Camera = World->SpawnActor<ACameraActor>();
			Camera->GetCameraComponent()->bConstrainAspectRatio = false;
			Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
				[this](int32 Width, int32 Height, const TArray<FColor>& Colors) {
					Size = FIntPoint(Width, Height);
					Pixels = Colors;
				});
			Look(Player, Viewer);
			AtQuality.Start();
			FAssetCompilingManager::Get().FinishAllCompilation();
			Since = FPlatformTime::Seconds() + ExposureSettle;
		}

		void Look(APlayerController& Player, AArchVizViewer& Viewer)
		{
			const FCondition& Now = Conditions[Condition];
			Viewer.SetSun(Now.Bearing, Now.Elevation);
			if (Now.bLamps != bLamps)
			{
				const ArchViz::FVariantSlot* Slot = Viewer.Loaded().Scene.VariantSlots.FindByPredicate(
					[](const ArchViz::FVariantSlot& S) { return S.Kind == TEXT("lighting"); });
				FString Said;
				Test.TestTrue(TEXT("lamps switch"), Slot && Viewer.Cycle(Slot->Id, Said));
				bLamps = Now.bLamps;
			}
			const FView& At = Views[View];
			Camera->SetActorLocationAndRotation(At.From, (At.Point - At.From).Rotation());
			Player.SetViewTarget(Camera.Get());
			Since = FPlatformTime::Seconds();
			bAsked = false;
		}

		void Read(APlayerController& Player)
		{
			const FView& At = Views[View];
			const FCondition& Now = Conditions[Condition];
			if (Size.X < 20 || Size.Y < 20 || Pixels.Num() != Size.X * Size.Y)
			{
				Test.AddError(TEXT("cannot read the screen"));
				return;
			}
			FVector2D OnScreen;
			const bool bInView = Player.ProjectWorldLocationToScreen(PlanFeet(0, 11.5, 4.5), OnScreen, false) &&
				OnScreen.X >= 0 && OnScreen.X < Size.X && OnScreen.Y >= 0 && OnScreen.Y < Size.Y;
			if (View == WallWithWindow || View == WallWithoutWindow)
			{
				Test.TestEqual(*FString::Printf(TEXT("%s: the window is in the view"), At.Name), bInView,
					At.bSeesWindow);
			}
			int32 White = 0;
			double Mean = 0;
			for (FColor& Color : Pixels)
			{
				White += Color.R >= 254 && Color.G >= 254 && Color.B >= 254;
				Mean += 0.2126 * Color.R + 0.7152 * Color.G + 0.0722 * Color.B;
				Color.A = 255;
			}
			double Sum = 0;
			int32 Count = 0;
			for (int32 Y = Size.Y / 2 - 10; Y < Size.Y / 2 + 10; ++Y)
			{
				for (int32 X = Size.X / 2 - 10; X < Size.X / 2 + 10; ++X, ++Count)
				{
					const FColor Color = Pixels[Y * Size.X + X];
					Sum += 0.2126 * Color.R + 0.7152 * Color.G + 0.0722 * Color.B;
				}
			}
			Shown[View] = Sum / Count;
			Clipped[View] = 100.0 * White / Pixels.Num();
			const double Exposed = ExposureStops(Player);
			const FString Line = FString::Printf(
				TEXT("ExposureProbe %s %s: shown %.1f of 255, screen mean %.1f, %.2f%% clipped, exposure %.1f"),
				Now.Name, At.Name, Shown[View], Mean / Pixels.Num(), Clipped[View], Exposed);
			// The engine holds Lumen's and the sky capture's cached light from
			// 12 stops below this setting to 8 above it, and says so on screen
			// past that (DEC-102).
			const IConsoleVariable* Cached =
				IConsoleManager::Get().FindConsoleVariable(TEXT("r.EyeAdaptation.CachedLightingPreExposure"));
			Test.TestTrue(*FString::Printf(TEXT("%s %s: the cached light holds exposure %.1f"), Now.Name, At.Name,
					Exposed),
				Cached && Exposed >= Cached->GetFloat() - 12 && Exposed <= Cached->GetFloat() + 8);
			Test.AddInfo(Line);
			UE_LOG(LogTemp, Display, TEXT("%s"), *Line);
			FImageUtils::SaveImageByExtension(*(Shots / FString(Now.Name) + TEXT("-") + At.Name + TEXT(".png")),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
		}

		/** The number the engine's clipping warning prints for the last frame. */
		double ExposureStops(APlayerController& Player)
		{
			ULocalPlayer* Local = Player.GetLocalPlayer();
			FViewport* Viewport = Local && Local->ViewportClient ? Local->ViewportClient->Viewport : nullptr;
			if (!Viewport)
			{
				Test.AddError(TEXT("no view"));
				return 0;
			}
			FSceneViewFamilyContext Family(FSceneViewFamily::ConstructionValues(
				Viewport, World->Scene, Local->ViewportClient->EngineShowFlags));
			FVector From;
			FRotator Facing;
			const FSceneView* Seen = Local->CalcSceneView(&Family, From, Facing, Viewport);
			return Seen && Seen->State ? FMath::Log2(1.0 / Seen->State->GetPreExposure()) : 0;
		}

		void Must(const TCHAR* What, bool bHolds)
		{
			Test.TestTrue(*FString::Printf(TEXT("%s: %s"), Conditions[Condition].Name, What), bHolds);
		}

		void Judge()
		{
			const FCondition& Now = Conditions[Condition];
			// The sun below the horizon and the lamps off: nothing lights the
			// room, and it may be black.
			if (!Now.bLamps && Now.Elevation < 0)
			{
				return;
			}
			Must(TEXT("the wall reads the same from both sides"),
				FMath::Abs(Shown[WallWithWindow] - Shown[WallWithoutWindow]) <= WallBound);
			for (const EView Wall : { WallWithWindow, WallWithoutWindow })
			{
				Must(TEXT("the wall is not near black"), Shown[Wall] >= 40);
				Must(TEXT("the wall is not washed out"), Shown[Wall] <= 225);
			}
			if (Now.Elevation >= 0)
			{
				Must(TEXT("outdoors is seen from inside"), Shown[PaneFromInside] >= 40);
				Must(TEXT("outdoors does not wash out from inside"), Shown[PaneFromInside] <= 250);
				Must(TEXT("the sunlit wall does not wash out"),
					Shown[OuterWall] <= 240 && Clipped[OuterWall] < 1);
			}
			Must(TEXT("indoors does not blind from outside"),
				Shown[PaneFromOutside] <= 235 && Clipped[PaneFromOutside] < 1);
			if (Now.bLamps)
			{
				Must(TEXT("a lit room is seen from outside"), Shown[PaneFromOutside] >= 20);
			}
		}

		/** `-ArchVizQuality=<n>`, for as long as the probe runs (T-602). */
		ArchViz::Tests::FProbeQuality AtQuality;
		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		TWeakObjectPtr<ACameraActor> Camera;
		FString Shots;
		int32 Condition = 0;
		int32 View = 0;
		double Since = 0;
		bool bAsked = false;
		bool bLamps = true;
		double Shown[ViewCount] = {};
		double Clipped[ViewCount] = {};
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizExposureProbeTest, "ArchViz.ExposureProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizExposureProbeTest::RunTest(const FString&)
{
	FString Shots;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizExposureShots="), Shots) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing the room (see ue_exposure_probe)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FReadExposure(*this, *World, Shots));
	return true;
}

#endif
