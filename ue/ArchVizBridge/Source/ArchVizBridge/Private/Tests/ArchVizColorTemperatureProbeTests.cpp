// SPDX-License-Identifier: MIT
// E and Shift+E in the running game (T-562): the keys reach the lights looked
// at, the screen says what they did, and a picture is taken of each value.
//
// It needs `-game -RenderOffscreen`, the room of T-562 as
// `-ArchVizPackage=<dir>` and `-ArchVizColorShots=<dir>`, which
// `cargo test -p archviz-xtask -- --ignored ue_color_temperature_probe` gives.
// Otherwise it does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizPawn.h"
#include "ArchVizViewer.h"
#include "ArchVizWaitForWalking.h"
#include "AssetCompilingManager.h"
#include "Components/LightComponent.h"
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
	/** Time for Lumen and the exposure to settle on a change. */
	constexpr double ColorSettle = 6;

	struct FStep
	{
		/** The picture's name. */
		FString Name;
		/** The label of the fixture stood under and looked at; 0 for the room view. */
		int32 At = 0;
		bool bShift = false;
		bool bPress = false;
		/** For the room view: the value every light is brought to. */
		int32 Room = 0;
		/** The status line after the step; not checked when null. */
		const TCHAR* Line = nullptr;
		/** The value of the fixture looked at, and of another of its group. */
		int32 Kelvin = 0;
		int32 Other = 0;
	};

	class FPressForColors final : public IAutomationLatentCommand
	{
	public:
		FPressForColors(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots)
			: Test(InTest), World(&InWorld), Shots(InShots)
		{
		}

		virtual ~FPressForColors() override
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
			if (Steps.IsEmpty())
			{
				return !Start(*Player, *Pawn);
			}
			const FStep& Step = Steps[Next];
			const double Waited = FPlatformTime::Seconds() - Since;
			// One thing a frame: Shift down, E down, both up.
			if (Frame < 3)
			{
				if (Frame == 0)
				{
					Face(*Player, *Pawn, Step);
					if (Step.bShift)
					{
						Key(*Player, EKeys::LeftShift, IE_Pressed);
					}
				}
				else if (Frame == 1 && Step.bPress)
				{
					Key(*Player, EKeys::E, IE_Pressed);
				}
				else if (Frame == 2)
				{
					if (Step.bPress)
					{
						Key(*Player, EKeys::E, IE_Released);
					}
					if (Step.bShift)
					{
						Key(*Player, EKeys::LeftShift, IE_Released);
					}
					Since = FPlatformTime::Seconds();
				}
				++Frame;
				return false;
			}
			// The line lasts 3 s, less than the light takes to settle: read it
			// while it is there.
			if (Waited < ColorSettle)
			{
				if (!Pawn->GetStatus().IsEmpty())
				{
					LineSaid = Pawn->GetStatus();
				}
				return false;
			}
			if (!bAsked)
			{
				Check(*Pawn, Step);
				Pixels.Reset();
				FScreenshotRequest::RequestScreenshot(false);
				bAsked = true;
				return false;
			}
			if (Pixels.IsEmpty())
			{
				if (Waited < 5 * ColorSettle)
				{
					return false;
				}
				Test.AddError(TEXT("no screenshot"));
				return true;
			}
			Save(Step);
			LineSaid.Empty();
			Frame = 0;
			bAsked = false;
			return ++Next == Steps.Num();
		}

	private:
		bool Start(APlayerController& Player, AArchVizPawn& Pawn)
		{
			TActorIterator<AArchVizViewer> Found(World.Get());
			if (!Found || Found->Loaded().Glows.Num() != 10)
			{
				Test.AddError(TEXT("no viewer with the ten fixtures"));
				return false;
			}
			Viewer = *Found;
			const auto Press = [](const TCHAR* Name, int32 At, const TCHAR* Line, int32 Kelvin, int32 Other) {
				return FStep{ Name, At, false, true, 0, Line, Kelvin, Other };
			};
			Steps = {
				{ TEXT("can-0-prompt"), 106, false, false, 0, TEXT(""), 3000, 3000 },
				Press(TEXT("can-1-e"), 106, TEXT("Color temperature 3500 K, 8 lights"), 3500, 3500),
				Press(TEXT("can-2-e"), 106, TEXT("Color temperature 4000 K, 8 lights"), 4000, 4000),
				Press(TEXT("can-3-e"), 106, TEXT("Color temperature 5000 K, 8 lights"), 5000, 5000),
				Press(TEXT("can-4-e"), 106, TEXT("Color temperature 2700 K, 8 lights"), 2700, 2700),
				{ TEXT("can-5-shift-e"), 106, true, true, 0, TEXT("Color temperature 3000 K, 1 light"), 3000, 2700 },
				{ TEXT("strip-0-prompt"), 109, false, false, 0, nullptr, 4000, 4000 },
				Press(TEXT("strip-1-e"), 109, TEXT("Color temperature 5000 K, 2 lights"), 5000, 5000),
				Press(TEXT("strip-2-e"), 109, TEXT("Color temperature 2700 K, 2 lights"), 2700, 2700),
				{ TEXT("strip-3-shift-e"), 109, true, true, 0, TEXT("Color temperature 3000 K, 1 light"), 3000, 2700 },
			};
			for (const int32 Kelvin : { 2700, 3000, 3500, 4000, 5000 })
			{
				Steps.Add({ FString::Printf(TEXT("room-%d"), Kelvin), 0, false, false, Kelvin });
			}
			Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
				[this](int32 Width, int32 Height, const TArray<FColor>& Colors) {
					Size = FIntPoint(Width, Height);
					Pixels = Colors;
				});
			// The editor compiles a shader when it is first drawn: let that end.
			Face(Player, Pawn, Steps[0]);
			FAssetCompilingManager::Get().FinishAllCompilation();
			return true;
		}

		FString IdOf(int32 Label) const
		{
			const FString Name = FString::Printf(TEXT("EQ-%d"), Label);
			const ArchViz::FElement* Found = Viewer->Loaded().Scene.Elements.FindByPredicate(
				[&](const ArchViz::FElement& E) { return E.Label == Name; });
			return Found ? Found->Id : FString();
		}

		int32 Shown(int32 Label) const
		{
			const ULightComponent* Light = Viewer->Loaded().Lights.FindRef(IdOf(Label));
			return Light ? FMath::RoundToInt32(Light->Temperature) : -1;
		}

		static void Key(APlayerController& Player, const FKey& Which, EInputEvent Event)
		{
			FViewport* Viewport = GEngine->GameViewport->Viewport;
			Player.InputKey(FInputKeyEventArgs::CreateSimulated(
				Which, Event, Event == IE_Released ? 0.f : 1.f, -1, INPUTDEVICEID_NONE, false, Viewport));
		}

		/** Below the fixture and a little to one side, looking at its face: north
		 *  of a can, south of a strip, whose north is the room's wall. */
		void Face(APlayerController& Player, AArchVizPawn& Pawn, const FStep& Step)
		{
			if (Step.At == 0)
			{
				// Along the room at eye height, a little down: walls, floor and
				// the far lights.
				const FVector Eye(18 * 30.48, -6 * 30.48, 165);
				Pawn.Stand(Eye, 0, 180);
				Player.SetControlRotation(FRotator(-5, 180, 0));
				// Every light to the value, by the group's own E.
				for (const int32 Label : { 101, 109 })
				{
					const TArray<FString> Slots = Viewer->SlotsOf(IdOf(Label));
					// At least once: a fixture Shift+E set apart comes back to
					// its group only when the group's E is pressed.
					for (int32 I = 0; !Slots.IsEmpty() && I < 5 && (I == 0 || Shown(Label) != Step.Room); ++I)
					{
						FString Said;
						Viewer->Cycle(Slots[0], Said);
					}
				}
				return;
			}
			const ULightComponent* Light = Viewer->Loaded().Lights.FindRef(IdOf(Step.At));
			const FVector At = Light->GetComponentLocation();
			const FVector Eye(At.X, At.Y + (Step.At < 109 ? -150 : 150), 162);
			const FRotator Look = (At - Eye).Rotation();
			Pawn.Stand(Eye, 0, Look.Yaw);
			Player.SetControlRotation(Look);
		}

		void Check(const AArchVizPawn& Pawn, const FStep& Step)
		{
			if (Step.At == 0)
			{
				for (int32 Label = 101; Label <= 110; ++Label)
				{
					Test.TestEqual(*(Step.Name + TEXT(" light")), Shown(Label), Step.Room);
				}
				return;
			}
			Test.TestEqual(*(Step.Name + TEXT(" prompt")), Pawn.GetPrompt().Label, FString(TEXT("Color temperature")));
			if (Step.Line)
			{
				Test.TestEqual(*(Step.Name + TEXT(" line")), LineSaid, FString(Step.Line));
			}
			Test.TestEqual(*(Step.Name + TEXT(" looked at")), Shown(Step.At), Step.Kelvin);
			Test.TestEqual(*(Step.Name + TEXT(" the next in its group")),
				Shown(Step.At == 106 ? 101 : 110), Step.Other);
		}

		void Save(const FStep& Step)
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
			const FString Line = FString::Printf(TEXT("ColorTemperatureProbe %s: mean %.1f %.1f %.1f"),
				*Step.Name, R / Pixels.Num(), G / Pixels.Num(), B / Pixels.Num());
			Test.AddInfo(Line);
			UE_LOG(LogTemp, Display, TEXT("%s"), *Line);
			FImageUtils::SaveImageByExtension(*(Shots / Step.Name + TEXT(".png")),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		TWeakObjectPtr<AArchVizViewer> Viewer;
		FString Shots;
		/** The line the step's key showed. */
		FString LineSaid;
		TArray<FStep> Steps;
		int32 Next = 0;
		int32 Frame = 0;
		double Since = 0;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
		bool bAsked = false;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizColorTemperatureProbeTest, "ArchViz.ColorTemperatureProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizColorTemperatureProbeTest::RunTest(const FString&)
{
	FString Shots;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizColorShots="), Shots) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing the room (see ue_color_temperature_probe)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FPressForColors(*this, *World, Shots));
	return true;
}

#endif
