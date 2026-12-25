// SPDX-License-Identifier: MIT
// The sun by date and time in the running game (T-603): a tap and a hold of T
// with real key and mouse events, the HUD's line, and the Light tab in both
// modes and without a site, pictured.
//
// It needs `-game -RenderOffscreen`, a room with a site as
// `-ArchVizPackage=<dir>`, the same room without one as
// `-ArchVizNoSitePackage=<dir>` and `-ArchVizClockShots=<dir>`, which
// `cargo test -p archviz-xtask -- --ignored ue_clock_probe` gives.
// Otherwise it does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizMenuHelpers.h"
#include "ArchVizPawn.h"
#include "ArchVizSolar.h"
#include "ArchVizViewer.h"
#include "ArchVizWaitForWalking.h"
#include "AssetCompilingManager.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerController.h"
#include "ImageUtils.h"
#include "InputKeyEventArgs.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

namespace
{
	/** Time for Lumen and the exposure to settle before a picture. */
	constexpr double ClockSettle = 8;

	class FRunTheClock final : public IAutomationLatentCommand
	{
	public:
		FRunTheClock(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots, const FString& InNoSite)
			: Test(InTest), World(&InWorld), Shots(InShots), NoSite(InNoSite)
		{
		}

		virtual ~FRunTheClock() override
		{
			UGameViewportClient::OnScreenshotCaptured().Remove(Captured);
		}

		virtual bool Update() override
		{
			APlayerController* Player = World.IsValid() ? World->GetFirstPlayerController() : nullptr;
			AArchVizPawn* Pawn = Player ? Player->GetPawn<AArchVizPawn>() : nullptr;
			TActorIterator<AArchVizViewer> Found(World.Get());
			if (!Pawn || !Found)
			{
				Test.AddError(TEXT("no player or viewer"));
				return true;
			}
			if (!Shot.IsEmpty())
			{
				return !Picture();
			}
			if (Frame == 0)
			{
				Start(*Player, *Pawn);
			}
			return Act(Frame++, *Player, *Pawn, **Found);
		}

	private:
		void Start(APlayerController& Player, AArchVizPawn& Pawn)
		{
			Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
				[this](int32 Width, int32 Height, const TArray<FColor>& Colors) {
					Size = FIntPoint(Width, Height);
					Pixels = Colors;
				});
			// In the room, facing the west window; the plan's feet.
			Pawn.Stand(FVector(12 * 30.48, -4 * 30.48, 165), 0, 180);
			Player.SetControlRotation(FRotator(-8, 180, 0));
			FAssetCompilingManager::Get().FinishAllCompilation();
		}

		static void Send(APlayerController& Player, const FKey& Which, EInputEvent Event, float Amount = 1)
		{
			FViewport* Viewport = GEngine->GameViewport->Viewport;
			Player.InputKey(FInputKeyEventArgs::CreateSimulated(Which, Event, Event == IE_Released ? 0.f : Amount,
				Event == IE_Axis ? 1 : -1, INPUTDEVICEID_NONE, false, Viewport));
		}

		/** One thing a frame, read a few frames later; true at the end. */
		bool Act(int32 At, APlayerController& Player, AArchVizPawn& Pawn, AArchVizViewer& Viewer)
		{
			const int32 June21 = ArchViz::DayOfYear(6, 21);
			switch (At)
			{
			case 0:
				Ask(TEXT("0-view-at-open"));
				break;
			case 2:
				Send(Player, EKeys::T, IE_Pressed);
				break;
			case 4:
				Send(Player, EKeys::T, IE_Released);
				break;
			case 7:
				Test.TestTrue(TEXT("a tap: by date and time"), Viewer.SunMode() == ArchViz::ESunMode::Clock);
				Test.TestEqual(TEXT("the default date, noon"), Pawn.GetSunLine(), FString(TEXT("Jun 21, 12:00 pm")));
				Ask(TEXT("1-hud-after-tap"));
				break;
			case 9:
				Looking = Player.GetControlRotation();
				Send(Player, EKeys::T, IE_Pressed);
				break;
			case 11:
				Send(Player, EKeys::MouseX, IE_Axis, 100);
				break;
			case 14:
				Test.TestTrue(TEXT("the mouse scrubs the time"), Viewer.ClockMinutes() > 720);
				Test.AddInfo(FString::Printf(TEXT("ClockProbe: 100 mouse counts are %.2f minutes"),
					Viewer.ClockMinutes() - 720));
				Test.TestTrue(TEXT("the view stayed"), Player.GetControlRotation().Equals(Looking, 1e-3));
				Send(Player, EKeys::MouseScrollUp, IE_Pressed);
				Send(Player, EKeys::MouseScrollUp, IE_Released);
				break;
			case 17:
				Test.TestEqual(TEXT("the wheel the date"), Viewer.ClockDay(), June21 + 1);
				Send(Player, EKeys::BackSpace, IE_Pressed);
				Send(Player, EKeys::BackSpace, IE_Released);
				break;
			case 20:
				Test.TestEqual(TEXT("Backspace: the date"), Viewer.ClockDay(), June21);
				Test.TestEqual(TEXT("Backspace: noon"), Viewer.ClockMinutes(), 720.0, 1e-9);
				Send(Player, EKeys::T, IE_Released);
				break;
			case 23:
				Test.TestTrue(TEXT("a use is no tap"), Viewer.SunMode() == ArchViz::ESunMode::Clock);
				Viewer.SetClock(ArchViz::DayOfYear(12, 21), 910);
				Send(Player, EKeys::T, IE_Pressed);
				break;
			case 26:
				Test.TestEqual(TEXT("the HUD"), Pawn.GetSunLine(), FString(TEXT("Dec 21, 3:10 pm")));
				Ask(TEXT("2-hud-dec21"));
				break;
			case 28:
				Send(Player, EKeys::T, IE_Released);
				break;
			case 31:
				Pawn.SetMenuTab(ArchViz::EMenuTab::Light);
				Pawn.SetMenuOpen(true);
				break;
			case 36:
				Ask(TEXT("3-light-date-and-time"));
				break;
			case 38:
				Test.TestTrue(TEXT("Direction"), ArchViz::Tests::Menu::Click(Pawn, TEXT("SunByDirection")));
				break;
			case 41:
				Ask(TEXT("4-light-direction"));
				break;
			case 43:
				Test.TestTrue(TEXT("Date and time"), ArchViz::Tests::Menu::Click(Pawn, TEXT("SunByDate")));
				Pawn.SetMenuOpen(false);
				break;
			case 46:
			{
				FString Error;
				Test.TestTrue(TEXT("the room without a site"), Viewer.Open(NoSite, Error));
				Pawn.SetMenuOpen(true);
				break;
			}
			case 51:
				Ask(TEXT("5-light-no-site"));
				break;
			case 53:
				Pawn.SetMenuOpen(false);
				break;
			case 56:
				Looking = Player.GetControlRotation();
				Send(Player, EKeys::T, IE_Pressed);
				break;
			case 58:
				Send(Player, EKeys::MouseX, IE_Axis, 100);
				break;
			case 61:
				Test.TestEqual(TEXT("no site"), Pawn.GetSunLine(),
					FString(TEXT("Sun by date and time needs a site")));
				Test.TestFalse(TEXT("the view turns"), Player.GetControlRotation().Equals(Looking, 1e-3));
				Ask(TEXT("6-hud-no-site"));
				break;
			case 63:
				Send(Player, EKeys::T, IE_Released);
				return true;
			default:
				break;
			}
			return false;
		}

		void Ask(const TCHAR* Name)
		{
			Shot = Name;
			bAsked = false;
			Since = FPlatformTime::Seconds();
		}

		/** The settle, then the picture with the HUD and the menu; false on failure. */
		bool Picture()
		{
			const double Waited = FPlatformTime::Seconds() - Since;
			if (Waited < ClockSettle)
			{
				return true;
			}
			if (!bAsked)
			{
				Pixels.Reset();
				FScreenshotRequest::RequestScreenshot(true);
				bAsked = true;
				return true;
			}
			if (Pixels.IsEmpty())
			{
				if (Waited < 5 * ClockSettle)
				{
					return true;
				}
				Test.AddError(TEXT("no screenshot"));
				return false;
			}
			for (FColor& Color : Pixels)
			{
				Color.A = 255;
			}
			FImageUtils::SaveImageByExtension(*(Shots / FString::Printf(TEXT("%s-%d.png"), *Shot, Size.Y)),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
			Shot.Empty();
			return true;
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		FString Shots;
		FString NoSite;
		FString Shot;
		int32 Frame = 0;
		bool bAsked = false;
		double Since = 0;
		FRotator Looking;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizClockProbeTest, "ArchViz.ClockProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizClockProbeTest::RunTest(const FString&)
{
	FString Shots, NoSite;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizClockShots="), Shots) ||
		!FParse::Value(FCommandLine::Get(), TEXT("ArchVizNoSitePackage="), NoSite) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing the room (see ue_clock_probe)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FRunTheClock(*this, *World, Shots, NoSite));
	return true;
}

#endif
