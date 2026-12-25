// SPDX-License-Identifier: MIT
// Every state of the reticle, the prompt and the line in the running game
// (T-600), pictured over a light room and over a dark one.
//
// It needs `-game -RenderOffscreen`, the room of
// `cargo test -p archviz-xtask -- --ignored ue_hud_probe` as
// `-ArchVizPackage=<dir>` and `-ArchVizHudShots=<dir>`. Otherwise it does
// nothing.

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
#include "HAL/FileManager.h"
#include "ImageUtils.h"
#include "InputKeyEventArgs.h"
#include "Misc/AutomationTest.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

namespace
{
	/** Time for the exposure and Lumen to settle on a view. */
	constexpr double HudSettle = 6;
	/** From a key to its picture: well inside the 3 s of the line. */
	constexpr double HudPress = 0.7;

	struct FHudStep
	{
		const TCHAR* Name;
		/** The prompt looked for: empty for an element that offers nothing, null
		 *  for whichever comes first of two. */
		const TCHAR* Label;
		bool bTwo;
		/** E or T, pressed before the picture. */
		FKey Key;
		/** Whether selections.json cannot be written. */
		bool bUnwritable;
	};

	const FHudStep HudSteps[] = {
		{ TEXT("1-ring"), TEXT(""), false, EKeys::Invalid, false },
		{ TEXT("2-color-temperature"), TEXT("Color temperature"), false, EKeys::Invalid, false },
		{ TEXT("3-material"), TEXT("Material"), false, EKeys::Invalid, false },
		{ TEXT("4-model"), TEXT("Model"), false, EKeys::Invalid, false },
		{ TEXT("5-lighting"), TEXT("Lighting"), false, EKeys::Invalid, false },
		{ TEXT("6-two-slots"), nullptr, true, EKeys::Invalid, false },
		{ TEXT("7-line"), TEXT("Color temperature"), false, EKeys::E, false },
		{ TEXT("8-error"), TEXT("Color temperature"), false, EKeys::E, true },
		{ TEXT("9-sun-t-held"), TEXT("Color temperature"), false, EKeys::T, false },
	};

	class FPictureHud final : public IAutomationLatentCommand
	{
	public:
		FPictureHud(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots, const FString& InPackage)
			: Test(InTest), World(&InWorld), Shots(InShots), Package(InPackage)
		{
		}

		virtual ~FPictureHud() override
		{
			UGameViewportClient::OnScreenshotCaptured().Remove(Captured);
		}

		virtual bool Update() override
		{
			APlayerController* Player = World.IsValid() ? World->GetFirstPlayerController() : nullptr;
			AArchVizPawn* Pawn = Player ? Player->GetPawn<AArchVizPawn>() : nullptr;
			TActorIterator<AArchVizViewer> Viewer(World.Get());
			if (!Pawn || !Viewer)
			{
				Test.AddError(TEXT("no player or no viewer"));
				return true;
			}
			const FHudStep& Step = HudSteps[Next];
			const double Now = FPlatformTime::Seconds();
			if (Stage == 0)
			{
				if (!Captured.IsValid())
				{
					Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
						[this](int32 Width, int32 Height, const TArray<FColor>& Colors) {
							Size = FIntPoint(Width, Height);
							Pixels = Colors;
						});
				}
				Light(**Viewer);
				if (!Aim(*Player, *Pawn, Step))
				{
					Test.AddError(FString::Printf(TEXT("nothing to look at for %s"), Step.Name));
					return true;
				}
				// The editor compiles a shader when it is first drawn: let that end.
				FAssetCompilingManager::Get().FinishAllCompilation();
				Since = Now;
				Stage = 1;
			}
			else if (Stage == 1 && Now - Since >= HudSettle)
			{
				if (Step.bUnwritable)
				{
					IFileManager::Get().MakeDirectory(*(Package / TEXT("selections.json.tmp")));
				}
				if (Step.Key.IsValid())
				{
					Key(*Player, Step.Key, IE_Pressed);
				}
				Since = Now;
				Stage = 2;
			}
			else if (Stage == 2 && Now - Since >= HudPress)
			{
				Pixels.Reset();
				FScreenshotRequest::RequestScreenshot(false);
				Stage = 3;
			}
			else if (Stage == 3 && !Pixels.IsEmpty())
			{
				Check(*Pawn, Step);
				Save(Step);
				if (Step.Key.IsValid())
				{
					Key(*Player, Step.Key, IE_Released);
				}
				IFileManager::Get().DeleteDirectory(*(Package / TEXT("selections.json.tmp")), false, true);
				Stage = 0;
				if (++Next == UE_ARRAY_COUNT(HudSteps))
				{
					Next = 0;
					return ++Pass == 2;
				}
			}
			else if (Stage == 3 && Now - Since > 30)
			{
				Test.AddError(TEXT("no screenshot"));
				return true;
			}
			return false;
		}

	private:
		/** The first pass by day with the lamps on, the second at night with them off. */
		void Light(AArchVizViewer& Viewer) const
		{
			Viewer.SetSun(225, Pass == 0 ? 55 : -18);
			const FString Want = Pass == 0 ? TEXT("Lamps on") : TEXT("Lamps off");
			for (const ArchViz::FVariantSlot& Slot : Viewer.Loaded().Scene.VariantSlots)
			{
				if (Slot.Kind == TEXT("lighting") && Viewer.Prompt(Slot.Id).Value != Want)
				{
					FString Said;
					Viewer.Cycle(FString(Slot.Id), Said);
					return;
				}
			}
		}

		static bool Matches(APlayerController& Player, AArchVizPawn& Pawn, const AArchVizViewer& Viewer,
			const FHudStep& Step, const FVector& Eye, const FRotator& Look)
		{
			Pawn.Stand(Eye, 0, Look.Yaw);
			Player.SetControlRotation(Look);
			Pawn.UpdatePrompt();
			const ArchViz::FPrompt& Prompt = Pawn.GetPrompt();
			if (Step.Label && !*Step.Label)
			{
				const FVector From = Pawn.EyeLocation();
				return Prompt.Label.IsEmpty() && !Viewer.ElementAt(From, From + Look.Vector() * 1e6).IsEmpty();
			}
			return (!Step.Label || Prompt.Label == Step.Label) && Prompt.Which.IsEmpty() != Step.bTwo;
		}

		/** Turns to the first view, from a few spots in the room, that has what the
		 *  step looks for well within it. */
		bool Aim(APlayerController& Player, AArchVizPawn& Pawn, const FHudStep& Step) const
		{
			TActorIterator<AArchVizViewer> Viewer(World.Get());
			// Feet east and north of the L-room's southwest corner.
			const FVector2D Spots[] = { { 10, 4 }, { 14, 4 }, { 4, 4 }, { 4, 12 }, { 18, 5 } };
			for (const FVector2D& Spot : Spots)
			{
				const FVector Eye(Spot.X * 30.48, -Spot.Y * 30.48, 162);
				// Nearly level first, then steeper, up and down in turn.
				for (int32 Step3 = 0; Step3 < 48; ++Step3)
				{
					const double Pitch = (Step3 % 2 ? 1 : -1) * 3 * (Step3 / 2);
					for (int32 Yaw = 180; Yaw < 540; Yaw += 3)
					{
						const auto At = [&](double Right, double Up) {
							return Matches(Player, Pawn, **Viewer, Step, Eye, FRotator(Pitch + Up, Yaw + Right, 0));
						};
						// A can is small: a degree of room around it.
						if (At(0, 0) && At(-1, 0) && At(1, 0) && At(0, -1) && At(0, 1))
						{
							return true;
						}
					}
				}
			}
			return false;
		}

		static void Key(APlayerController& Player, const FKey& Which, EInputEvent Event)
		{
			FViewport* Viewport = GEngine->GameViewport->Viewport;
			Player.InputKey(FInputKeyEventArgs::CreateSimulated(
				Which, Event, Event == IE_Released ? 0.f : 1.f, -1, INPUTDEVICEID_NONE, false, Viewport));
		}

		void Check(const AArchVizPawn& Pawn, const FHudStep& Step)
		{
			const FString Name = FString::Printf(TEXT("%s %s"), Step.Name, Pass == 0 ? TEXT("light") : TEXT("dark"));
			const FColor Center = Pixels[Size.Y / 2 * Size.X + Size.X / 2];
			const bool bBlue = Center.B > 200 && Center.R < 80;
			Test.TestEqual(*(Name + TEXT(": blue at the center")), bBlue,
				Pawn.Reticle() == ArchViz::EReticle::Solid);
			if (Step.Key == EKeys::T)
			{
				Test.TestTrue(*(Name + TEXT(": hidden")), Pawn.Reticle() == ArchViz::EReticle::Hidden);
				Test.TestTrue(*(Name + TEXT(": the sun's line")), Pawn.Line().Text.StartsWith(TEXT("Sun: ")));
			}
			else if (Step.Key == EKeys::E)
			{
				Test.TestEqual(*(Name + TEXT(": red")), Pawn.Line().bError, Step.bUnwritable);
				Test.TestFalse(*(Name + TEXT(": a line")), Pawn.Line().Text.IsEmpty());
			}
			Test.AddInfo(FString::Printf(TEXT("%s: prompt '%s' '%s' '%s', line '%s'"), *Name, *Pawn.GetPrompt().Label,
				*Pawn.GetPrompt().Value, *Pawn.GetPrompt().Which, *Pawn.Line().Text));
		}

		void Save(const FHudStep& Step)
		{
			for (FColor& Color : Pixels)
			{
				Color.A = 255;
			}
			FImageUtils::SaveImageByExtension(
				*(Shots / FString::Printf(TEXT("%s-%s.png"), Step.Name, Pass == 0 ? TEXT("light") : TEXT("dark"))),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		FString Shots;
		FString Package;
		int32 Pass = 0;
		int32 Next = 0;
		int32 Stage = 0;
		double Since = 0;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizHudProbeTest, "ArchViz.HudProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizHudProbeTest::RunTest(const FString&)
{
	FString Shots, Package;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizHudShots="), Shots) ||
		!FParse::Value(FCommandLine::Get(), TEXT("ArchVizPackage="), Package) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing the room (see ue_hud_probe)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FPictureHud(*this, *World, Shots, Package));
	return true;
}

#endif
