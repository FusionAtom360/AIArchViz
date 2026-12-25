// SPDX-License-Identifier: MIT
// T in the running game (T-565): the keys and the mouse reach the sun, the
// view stays put while T is held, and pictures are taken of day, dusk, below
// the horizon and night, inside and out.
//
// It needs `-game -RenderOffscreen`, the room of T-565 as
// `-ArchVizPackage=<dir>` and `-ArchVizSunShots=<dir>`, which
// `cargo test -p archviz-xtask -- --ignored ue_sun_probe` gives.
// Otherwise it does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizPawn.h"
#include "ArchVizViewer.h"
#include "ArchVizWaitForWalking.h"
#include "AssetCompilingManager.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerController.h"
#include "ImageUtils.h"
#include "InputKeyEventArgs.h"
#include "Misc/AutomationTest.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

namespace
{
	/** Time for Lumen, the sky capture and the exposure to settle on a change. */
	constexpr double SunSettle = 8;

	/** One view under one sun. */
	struct FSunShot
	{
		const TCHAR* Name;
		/** Eye in the plan's feet, and where it looks: yaw as in the world. */
		double X, Y, Yaw, Pitch;
		double Bearing, Elevation;
		bool bLampsOff = false;
	};

	const FSunShot SunShots[] = {
		{ TEXT("in-0-default"), 12, 4, 180, -8, 313.731944, 16.285559 },
		{ TEXT("in-1-day"), 12, 4, 180, -8, 260, 30 },
		{ TEXT("in-2-dusk"), 12, 4, 180, -8, 270, 3 },
		{ TEXT("in-3-below"), 12, 4, 180, -8, 270, -4 },
		{ TEXT("in-4-night"), 12, 4, 180, -8, 270, -18 },
		{ TEXT("out-0-default"), -16, 2, -25, 0, 313.731944, 16.285559 },
		{ TEXT("out-1-day"), -16, 2, -25, 0, 260, 30 },
		{ TEXT("out-2-dusk"), -16, 2, -25, 0, 270, 3 },
		{ TEXT("out-3-below"), -16, 2, -25, 0, 270, -4 },
		{ TEXT("out-4-night"), -16, 2, -25, 0, 270, -18 },
		{ TEXT("out-5-under"), -16, 2, -25, 0, 270, -10 },
		{ TEXT("off-in-1-day"), 12, 4, 180, -8, 270, 20, true },
		{ TEXT("off-in-2-dusk"), 12, 4, 180, -8, 270, 3, true },
		{ TEXT("off-in-3-below"), 12, 4, 180, -8, 270, -4, true },
		{ TEXT("off-in-4-night"), 12, 4, 180, -8, 270, -18, true },
		{ TEXT("off-out-1-day"), -16, 2, -25, 0, 260, 30, true },
		{ TEXT("off-out-3-below"), -16, 2, -25, 0, 270, -4, true },
		{ TEXT("off-out-4-night"), -16, 2, -25, 0, 270, -18, true },
	};

	class FMoveTheSun final : public IAutomationLatentCommand
	{
	public:
		FMoveTheSun(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots)
			: Test(InTest), World(&InWorld), Shots(InShots)
		{
		}

		virtual ~FMoveTheSun() override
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
			if (Frame < 0)
			{
				Start(*Player, *Pawn);
				return false;
			}
			// The keys first, one thing a frame, then the pictures.
			if (Frame < KeyFrames)
			{
				Keys(*Player, *Pawn, **Found);
				++Frame;
				Since = FPlatformTime::Seconds();
				return false;
			}
			return Picture(*Player, *Pawn, **Found);
		}

	private:
		static constexpr int32 KeyFrames = 34;

		void Start(APlayerController& Player, AArchVizPawn& Pawn)
		{
			Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
				[this](int32 Width, int32 Height, const TArray<FColor>& Colors) {
					Size = FIntPoint(Width, Height);
					Pixels = Colors;
				});
			Face(Player, Pawn, SunShots[0]);
			FAssetCompilingManager::Get().FinishAllCompilation();
			Frame = 0;
		}

		static void Send(APlayerController& Player, const FKey& Which, EInputEvent Event, float Amount = 1)
		{
			FViewport* Viewport = GEngine->GameViewport->Viewport;
			Player.InputKey(FInputKeyEventArgs::CreateSimulated(Which, Event, Event == IE_Released ? 0.f : Amount,
				Event == IE_Axis ? 1 : -1, INPUTDEVICEID_NONE, false, Viewport));
		}

		/** Each step is read a few frames after it is sent. */
		void Keys(APlayerController& Player, AArchVizPawn& Pawn, const AArchVizViewer& Viewer)
		{
			const ArchViz::FSun& Sun = Viewer.Sun();
			switch (Frame)
			{
			case 0:
				Looking = Player.GetControlRotation();
				Was = Sun;
				Send(Player, EKeys::T, IE_Pressed);
				break;
			case 2:
				Test.TestTrue(TEXT("T shows the line"), Pawn.GetSunLine().StartsWith(TEXT("Sun: bearing 314")));
				Send(Player, EKeys::MouseX, IE_Axis, 100);
				break;
			case 3:
				Send(Player, EKeys::MouseY, IE_Axis, 100);
				break;
			case 6:
				MouseTurn = Sun.Bearing - Was.Bearing;
				MouseLift = Sun.Elevation - Was.Elevation;
				Test.AddInfo(FString::Printf(TEXT("SunProbe: 100 mouse counts turn %.3f, lift %.3f degrees"),
					MouseTurn, MouseLift));
				Test.TestTrue(TEXT("right turns it"), MouseTurn > 0);
				Test.TestTrue(TEXT("up lifts it"), MouseLift > 0);
				Test.TestTrue(TEXT("the view stayed"), Player.GetControlRotation().Equals(Looking, 1e-3));
				Was = Sun;
				Send(Player, EKeys::LeftShift, IE_Pressed);
				break;
			case 8:
				Send(Player, EKeys::MouseX, IE_Axis, 100);
				break;
			case 11:
				Test.TestEqual(TEXT("Shift a fifth"), Sun.Bearing - Was.Bearing, MouseTurn / 5, 1e-3);
				Send(Player, EKeys::LeftShift, IE_Released);
				Was = Sun;
				Send(Player, EKeys::MouseScrollUp, IE_Pressed);
				Send(Player, EKeys::MouseScrollUp, IE_Released);
				break;
			case 14:
				Test.TestEqual(TEXT("wheel up"), Sun.Elevation - Was.Elevation, 1.0, 1e-6);
				Was = Sun;
				Send(Player, EKeys::MouseScrollDown, IE_Pressed);
				Send(Player, EKeys::MouseScrollDown, IE_Released);
				break;
			case 17:
				Test.TestEqual(TEXT("wheel down"), Sun.Elevation - Was.Elevation, -1.0, 1e-6);
				Send(Player, EKeys::BackSpace, IE_Pressed);
				Send(Player, EKeys::BackSpace, IE_Released);
				break;
			case 20:
				Test.TestEqual(TEXT("Backspace bearing"), Sun.Bearing, 313.731944, 1e-6);
				Test.TestEqual(TEXT("Backspace elevation"), Sun.Elevation, 16.285559, 1e-6);
				Send(Player, EKeys::T, IE_Released);
				break;
			case 23:
				Test.TestFalse(TEXT("the line lingers"), Pawn.GetSunLine().IsEmpty());
				// Without T the mouse looks again and leaves the sun.
				Looking = Player.GetControlRotation();
				Was = Sun;
				Send(Player, EKeys::MouseX, IE_Axis, 100);
				break;
			case 26:
				Test.TestFalse(TEXT("the view turns"), Player.GetControlRotation().Equals(Looking, 1e-3));
				Test.TestEqual(TEXT("the sun stays"), Sun.Bearing, Was.Bearing, 1e-9);
				Send(Player, EKeys::MouseScrollUp, IE_Pressed);
				Send(Player, EKeys::MouseScrollUp, IE_Released);
				Send(Player, EKeys::BackSpace, IE_Pressed);
				Send(Player, EKeys::BackSpace, IE_Released);
				break;
			case 29:
				Test.TestEqual(TEXT("the wheel without T"), Sun.Elevation, Was.Elevation, 1e-9);
				break;
			default:
				break;
			}
		}

		/** A shot's sun and view, the settle, the picture. The last one holds T. */
		bool Picture(APlayerController& Player, AArchVizPawn& Pawn, AArchVizViewer& Viewer)
		{
			const int32 Count = UE_ARRAY_COUNT(SunShots);
			const bool bLine = Next == Count;
			const FSunShot& Shot = SunShots[bLine ? 2 : Next];
			if (!bPlaced)
			{
				Viewer.SetSun(Shot.Bearing, Shot.Elevation);
				if (Shot.bLampsOff != bOff)
				{
					Switch(Viewer);
				}
				Face(Player, Pawn, Shot);
				if (bLine)
				{
					Send(Player, EKeys::T, IE_Pressed);
				}
				bPlaced = true;
				Since = FPlatformTime::Seconds();
				return false;
			}
			const double Waited = FPlatformTime::Seconds() - Since;
			if (Waited < SunSettle)
			{
				return false;
			}
			if (!bAsked)
			{
				Pixels.Reset();
				// The HUD is in the picture only when asked for.
				FScreenshotRequest::RequestScreenshot(bLine);
				bAsked = true;
				return false;
			}
			if (Pixels.IsEmpty())
			{
				if (Waited < 5 * SunSettle)
				{
					return false;
				}
				Test.AddError(TEXT("no screenshot"));
				return true;
			}
			Save(bLine ? TEXT("hud-line") : Shot.Name);
			bPlaced = bAsked = false;
			if (bLine)
			{
				Send(Player, EKeys::T, IE_Released);
			}
			return ++Next > Count;
		}

		/** The room's lighting slot, to its other preset: lamps off or on. */
		void Switch(AArchVizViewer& Viewer)
		{
			const ArchViz::FVariantSlot* Slot = Viewer.Loaded().Scene.VariantSlots.FindByPredicate(
				[](const ArchViz::FVariantSlot& S) { return S.Kind == TEXT("lighting"); });
			FString Said;
			Test.TestTrue(TEXT("lamps switch"), Slot && Viewer.Cycle(Slot->Id, Said));
			bOff = !bOff;
		}

		/** The plan's feet; the world's Y is the document's south. */
		static void Face(APlayerController& Player, AArchVizPawn& Pawn, const FSunShot& Shot)
		{
			const FVector Eye(Shot.X * 30.48, -Shot.Y * 30.48, 165);
			Pawn.Stand(Eye, 0, Shot.Yaw);
			Player.SetControlRotation(FRotator(Shot.Pitch, Shot.Yaw, 0));
		}

		void Save(const TCHAR* Name)
		{
			if (Size.X < 20 || Size.Y < 20 || Pixels.Num() != Size.X * Size.Y)
			{
				Test.AddError(TEXT("cannot read the screen"));
				return;
			}
			double R = 0, G = 0, B = 0;
			for (FColor& Color : Pixels)
			{
				R += Color.R;
				G += Color.G;
				B += Color.B;
				Color.A = 255;
			}
			const FString Line = FString::Printf(TEXT("SunProbe %s: mean %.1f %.1f %.1f"), Name,
				R / Pixels.Num(), G / Pixels.Num(), B / Pixels.Num());
			Test.AddInfo(Line);
			UE_LOG(LogTemp, Display, TEXT("%s"), *Line);
			FImageUtils::SaveImageByExtension(*(Shots / FString(Name) + TEXT(".png")),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		FString Shots;
		int32 Frame = -1;
		int32 Next = 0;
		bool bPlaced = false;
		bool bAsked = false;
		bool bOff = false;
		double Since = 0;
		FRotator Looking;
		ArchViz::FSun Was;
		double MouseTurn = 0;
		double MouseLift = 0;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSunProbeTest, "ArchViz.SunProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizSunProbeTest::RunTest(const FString&)
{
	FString Shots;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizSunShots="), Shots) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing the room (see ue_sun_probe)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FMoveTheSun(*this, *World, Shots));
	return true;
}

#endif
