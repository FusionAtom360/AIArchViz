// SPDX-License-Identifier: MIT
// The Esc menu in the running game (T-601), worked with real key and mouse
// events and pictured with the screen's UI.
//
// It needs `-game -RenderOffscreen`, the room of
// `cargo test -p archviz-xtask -- --ignored ue_menu_probe` as
// `-ArchVizPackage=<dir>`, `-ArchVizMenuShots=<dir>` and
// `-ArchVizMenuRun=first` or `second`, the second a restart of the first.
// Otherwise it does nothing.

#include "ArchVizMenuHelpers.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizSettings.h"
#include "AssetCompilingManager.h"
#include "Engine/GameViewportClient.h"
#include "Framework/Application/SlateApplication.h"
#include "GameFramework/PlayerController.h"
#include "ImageUtils.h"
#include "InputKeyEventArgs.h"
#include "Layout/WidgetPath.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

namespace
{
	using namespace ArchViz::Tests::Menu;

	/** Time for the exposure and Lumen to settle on the view. */
	constexpr double MenuSettle = 8;
	/** From an input to its picture. */
	constexpr double MenuPause = 1;

	class FPictureMenu final : public IAutomationLatentCommand
	{
	public:
		FPictureMenu(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots, const FString& InPackage,
			bool bInSecond)
			: Test(InTest), World(&InWorld), Shots(InShots), Package(InPackage), bSecond(bInSecond)
		{
		}

		virtual ~FPictureMenu() override
		{
			UGameViewportClient::OnScreenshotCaptured().Remove(Captured);
		}

		virtual bool Update() override
		{
			APlayerController* Player = World.IsValid() ? World->GetFirstPlayerController() : nullptr;
			AArchVizPawn* Pawn = Player ? Player->GetPawn<AArchVizPawn>() : nullptr;
			if (!Pawn)
			{
				Test.AddError(TEXT("no player"));
				return true;
			}
			const double Now = FPlatformTime::Seconds();
			if (Since == 0)
			{
				Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
					[this](int32 Width, int32 Height, const TArray<FColor>& Colors) {
						Size = FIntPoint(Width, Height);
						Pixels = Colors;
					});
				FAssetCompilingManager::Get().FinishAllCompilation();
				Since = Now;
				Wait = MenuSettle;
				return false;
			}
			if (!Shot.IsEmpty())
			{
				// A picture is on its way.
				if (Pixels.IsEmpty())
				{
					if (Now - Since > 30)
					{
						Test.AddError(TEXT("no screenshot"));
						return true;
					}
					return false;
				}
				Save();
				Since = Now;
				Wait = 0;
			}
			if (Now - Since < Wait)
			{
				return false;
			}
			const bool bDone = bSecond ? Second(*Player, *Pawn) : First(*Player, *Pawn);
			Since = Now;
			Wait = MenuPause;
			++Step;
			return bDone;
		}

	private:
		/** Every part of the menu; it leaves a sensitivity behind. */
		bool First(APlayerController& Player, AArchVizPawn& Pawn)
		{
			switch (Step)
			{
			case 0:
				Test.TestEqual(TEXT("sensitivity at first"), ArchViz::Sensitivity(), 1.0f, 0.001f);
				Picture(TEXT("0-walking"));
				break;
			case 1:
				Walking(Player, EKeys::Escape);
				break;
			case 2:
				Test.TestTrue(TEXT("Esc opens the menu"), Pawn.MenuOpen());
				Test.TestTrue(TEXT("with a pointer"), Player.ShouldShowMouseCursor());
				Picture(TEXT("1-project"));
				break;
			case 3:
				Press(Pawn, TEXT("Group1"));
				break;
			case 4:
				Test.TestTrue(TEXT("a click opens a group"), Shows(Pawn, TEXT("clearance back")));
				Picture(TEXT("2-project-open"));
				break;
			case 5:
				Press(Pawn, TEXT("TabControls"));
				break;
			case 6:
				Test.TestTrue(TEXT("a click shows Controls"), Shows(Pawn, TEXT("Sensitivity")));
				Picture(TEXT("3-controls"));
				break;
			case 7:
				Press(Pawn, TEXT("TabProject"));
				break;
			case 8:
				FFileHelper::LoadFileToString(Scene, *(Package / TEXT("scene.json")));
				FFileHelper::SaveStringToFile(TEXT("{"), *(Package / TEXT("scene.json")));
				Typed(EKeys::R);
				break;
			case 9:
				Test.TestTrue(TEXT("R reaches the menu"), Texts(Pawn).Contains(TEXT("not reloaded: ")));
				Picture(TEXT("4-reload-failed"));
				break;
			case 10:
				FFileHelper::SaveStringToFile(Scene, *(Package / TEXT("scene.json")),
					FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
				Typed(EKeys::Escape);
				break;
			case 11:
				Test.TestFalse(TEXT("Esc closes it"), Pawn.MenuOpen());
				Test.TestFalse(TEXT("and the pointer"), Player.ShouldShowMouseCursor());
				Walking(Player, EKeys::Escape);
				break;
			case 12:
				Test.TestTrue(TEXT("Esc opens it again"), Pawn.MenuOpen());
				Press(Pawn, TEXT("Resume"));
				break;
			case 13:
				Test.TestFalse(TEXT("Resume closes it"), Pawn.MenuOpen());
				Picture(TEXT("5-walking-again"));
				break;
			case 14:
				Walking(Player, EKeys::Escape);
				break;
			case 15:
				Press(Pawn, TEXT("TabControls"));
				break;
			case 16:
			{
				const TSharedPtr<SWidget> Slider = Tagged(Pawn, TEXT("Sensitivity"));
				// A press three quarters along the slider.
				if (Slider)
				{
					Mouse(Slider->GetTickSpaceGeometry().GetAbsolutePositionAtCoordinates(FVector2D(0.75, 0.5)));
				}
				break;
			}
			case 17:
				Test.TestTrue(TEXT("the slider set it"), ArchViz::Sensitivity() > 2);
				Test.AddInfo(FString::Printf(TEXT("sensitivity left at %.3f"), ArchViz::Sensitivity()));
				Typed(EKeys::Escape);
				break;
			default:
				return true;
			}
			return false;
		}

		/** After a restart: the sensitivity is still there, and is put back. */
		bool Second(APlayerController& Player, AArchVizPawn& Pawn)
		{
			switch (Step)
			{
			case 0:
				Test.TestTrue(TEXT("the sensitivity survived the restart"), ArchViz::Sensitivity() > 2);
				Test.AddInfo(FString::Printf(TEXT("sensitivity after restart %.3f"), ArchViz::Sensitivity()));
				Walking(Player, EKeys::Escape);
				break;
			case 1:
				Press(Pawn, TEXT("TabControls"));
				break;
			case 2:
				Picture(TEXT("6-controls-after-restart"));
				break;
			case 3:
				ArchViz::SetSensitivity(1);
				Typed(EKeys::Escape);
				break;
			default:
				return true;
			}
			return false;
		}

		/** A key of the walking view, through the player's input. */
		static void Walking(APlayerController& Player, const FKey& Key)
		{
			FViewport* Viewport = GEngine->GameViewport->Viewport;
			for (const EInputEvent Event : { IE_Pressed, IE_Released })
			{
				Player.InputKey(FInputKeyEventArgs::CreateSimulated(
					Key, Event, Event == IE_Released ? 0.f : 1.f, -1, INPUTDEVICEID_NONE, false, Viewport));
			}
		}

		/** A key typed, to whatever has the keyboard: the menu. */
		static void Typed(const FKey& Key)
		{
			const FKeyEvent Event(Key, FModifierKeysState(), 0, false, 0, 0);
			FSlateApplication::Get().ProcessKeyDownEvent(Event);
			FSlateApplication::Get().ProcessKeyUpEvent(Event);
		}

		/** A click at a point of the screen, on whatever is under it there. */
		void Mouse(const FVector2D& At) const
		{
			FSlateApplication& Slate = FSlateApplication::Get();
			const FWidgetPath Under = Slate.LocateWindowUnderMouse(At, Slate.GetInteractiveTopLevelWindows());
			if (!Under.IsValid())
			{
				Test.AddError(TEXT("nothing under the pointer"));
				return;
			}
			// The pointer goes there first: a button takes a click only under it.
			Slate.ProcessMouseMoveEvent(FPointerEvent(0, At, At, TSet<FKey>(), EKeys::Invalid, 0, FModifierKeysState()));
			const TSet<FKey> Down = { EKeys::LeftMouseButton };
			Slate.RoutePointerDownEvent(Under,
				FPointerEvent(0, At, At, Down, EKeys::LeftMouseButton, 0, FModifierKeysState()));
			Slate.RoutePointerUpEvent(Under,
				FPointerEvent(0, At, At, TSet<FKey>(), EKeys::LeftMouseButton, 0, FModifierKeysState()));
		}

		/** A click in the middle of the button tagged `Tag`. */
		void Press(const AArchVizPawn& Pawn, const TCHAR* Tag) const
		{
			const TSharedPtr<SWidget> Button = Tagged(Pawn, Tag);
			if (!Button)
			{
				Test.AddError(FString::Printf(TEXT("no button %s"), Tag));
				return;
			}
			Mouse(Button->GetTickSpaceGeometry().GetAbsolutePositionAtCoordinates(FVector2D(0.5, 0.5)));
		}

		void Picture(const TCHAR* Name)
		{
			Shot = Name;
			Pixels.Reset();
			FScreenshotRequest::RequestScreenshot(true);
		}

		void Save()
		{
			for (FColor& Color : Pixels)
			{
				Color.A = 255;
			}
			FImageUtils::SaveImageByExtension(
				*(Shots / FString::Printf(TEXT("%s-%d.png"), *Shot, Size.Y)),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
			Test.AddInfo(FString::Printf(TEXT("%s: %d x %d"), *Shot, Size.X, Size.Y));
			Shot.Empty();
			Pixels.Reset();
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		FString Shots;
		FString Package;
		bool bSecond = false;
		int32 Step = 0;
		double Since = 0;
		double Wait = 0;
		FString Shot;
		FString Scene;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMenuProbeTest, "ArchViz.MenuProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizMenuProbeTest::RunTest(const FString&)
{
	FString Shots, Package, Run;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizMenuShots="), Shots) ||
		!FParse::Value(FCommandLine::Get(), TEXT("ArchVizPackage="), Package) ||
		!FParse::Value(FCommandLine::Get(), TEXT("ArchVizMenuRun="), Run) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing the room (see ue_menu_probe)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FPictureMenu(*this, *World, Shots, Package, Run == TEXT("second")));
	return true;
}

#endif
