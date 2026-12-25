// SPDX-License-Identifier: MIT
// Surfaces the T-405b sun does not reach are lit by the sky and by what the
// sun does reach (T-580, Q-160), and the sunlit ones do not wash out.
//
// It reads the main view of a running game: a scene capture never updates the
// real time sky light, so a capture cannot see what the sky lights. It needs
// `-game -RenderOffscreen`, the package of `-ArchVizPackage=<dir>` (the
// L-room with a window in its west wall) and `-ArchVizIndirectShots=<dir>`,
// which `cargo test -p archviz-xtask -- --ignored ue_indirect_probe` gives.
// Otherwise it does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizProbeQuality.h"
#include "ArchVizWaitForWalking.h"
#include "AssetCompilingManager.h"
#include "Camera/CameraActor.h"
#include "Camera/CameraComponent.h"
#include "Engine/DirectionalLight.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerController.h"
#include "ImageUtils.h"
#include "Misc/AutomationTest.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

namespace
{
	/** Time for Lumen and the automatic exposure to settle on a new view. */
	constexpr double Settle = 8;

	/** A point of the room in the document's feet; the world's Y is the document's south. */
	FVector Feet(double X, double Y, double Z)
	{
		return FVector(X, -Y, Z) * 30.48;
	}

	/** What a spot has to show: `Reported` is measured and saved, nothing more. */
	enum class EMust
	{
		BeLit,
		NotWashOut,
		Reported
	};

	struct FSpot
	{
		const TCHAR* Name;
		const TCHAR* File;
		FVector Point;
		FVector From;
		EMust Must;
	};

	/** Looks from each spot's eye at its point, one after the other, and reads the screen. */
	class FLookAtSpots final : public IAutomationLatentCommand
	{
	public:
		FLookAtSpots(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots)
			: Test(InTest), World(&InWorld), Shots(InShots)
		{
		}

		virtual ~FLookAtSpots() override
		{
			UGameViewportClient::OnScreenshotCaptured().Remove(Captured);
		}

		virtual bool Update() override
		{
			APlayerController* Player = World.IsValid() ? World->GetFirstPlayerController() : nullptr;
			if (!Player)
			{
				Test.AddError(TEXT("no player"));
				return true;
			}
			if (Spots.IsEmpty())
			{
				return !Start();
			}
			if (FPlatformTime::Seconds() - Since < Settle)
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
				if (FPlatformTime::Seconds() - Since < 4 * Settle)
				{
					return false;
				}
				Test.AddError(TEXT("no screenshot"));
				return true;
			}
			Read(Spots[Next]);
			if (++Next == Spots.Num())
			{
				return true;
			}
			Look(*Player);
			return false;
		}

	private:
		bool Start()
		{
			TActorIterator<ADirectionalLight> Sun(World.Get());
			if (!Sun)
			{
				Test.AddError(TEXT("no sun"));
				return false;
			}
			// The sun comes from the north west: the north wall's face in the
			// room and the south wall's outer face are turned away from it, the
			// west wall's outer face toward it. The floor patch is where it comes
			// through the middle of a pane of the window.
			const FVector Ray = Sun->GetActorForwardVector();
			const FVector Pane = Feet(0, 11, 4.5);
			const FVector Patch = Pane + Ray * (Pane.Z / -Ray.Z);
			Spots = {
				{ TEXT("shaded wall in the room"), TEXT("room-wall"), Feet(4, 14.75, 5), Feet(6, 9, 5.5), EMust::BeLit },
				{ TEXT("shaded outer wall"), TEXT("outer-shaded"), Feet(16, -0.25, 5), Feet(16, -10, 5.5), EMust::BeLit },
				{ TEXT("sunlit outer wall"), TEXT("outer-sunlit"), Feet(-0.25, 3, 5), Feet(-10, 3, 5.5),
					EMust::NotWashOut },
				{ TEXT("sunlit floor"), TEXT("floor-sunlit"), Patch, Patch + Feet(-1, 1, 5), EMust::NotWashOut },
				// The window's own wall, under the sill, with the exposure set
				// for the sky in the window: it gets one bounce and stays dim
				// (Q-163).
				{ TEXT("window wall in the room"), TEXT("window-wall"), Feet(0.25, 12, 2), Feet(7, 12, 5.5),
					EMust::Reported },
			};
			Camera = World->SpawnActor<ACameraActor>();
			Camera->GetCameraComponent()->bConstrainAspectRatio = false;
			// Taking the pixels here also keeps the engine from saving its own file.
			Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
				[this](int32 Width, int32 Height, const TArray<FColor>& Colors) {
					Size = FIntPoint(Width, Height);
					Pixels = Colors;
				});
			Look(*World->GetFirstPlayerController());
			// The editor compiles a shader when it is first drawn: let that end,
			// and give the first view as long again.
			AtQuality.Start();
			FAssetCompilingManager::Get().FinishAllCompilation();
			Since = FPlatformTime::Seconds() + Settle;
			return true;
		}

		void Look(APlayerController& Player)
		{
			const FSpot& Spot = Spots[Next];
			Camera->SetActorLocationAndRotation(Spot.From, (Spot.Point - Spot.From).Rotation());
			Player.SetViewTarget(Camera.Get());
			Since = FPlatformTime::Seconds();
			bAsked = false;
		}

		void Read(const FSpot& Spot)
		{
			if (Size.X < 20 || Size.Y < 20 || Pixels.Num() != Size.X * Size.Y)
			{
				Test.AddError(TEXT("cannot read the screen"));
				return;
			}
			// Washed out is detail lost: pixels at white in every channel.
			int32 White = 0;
			for (const FColor& Color : Pixels)
			{
				White += Color.R >= 254 && Color.G >= 254 && Color.B >= 254;
			}
			const double Clipped = 100.0 * White / Pixels.Num();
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
			const double Shown = Sum / Count;
			const FString Line = FString::Printf(TEXT("IndirectProbe %s: shown %.1f of 255, %.2f%% of the screen clipped"),
				Spot.Name, Shown, Clipped);
			Test.AddInfo(Line);
			UE_LOG(LogTemp, Display, TEXT("%s"), *Line);
			for (FColor& Color : Pixels)
			{
				Color.A = 255;
			}
			FImageUtils::SaveImageByExtension(*(Shots / Spot.File + TEXT(".png")),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
			if (Spot.Must == EMust::NotWashOut)
			{
				// Short of white, with nothing on the screen lost to it (DEC-71;
				// the text of the Proposed list is the few pixels always white).
				Test.TestTrue(*FString::Printf(TEXT("%s does not wash out"), Spot.Name),
					Shown <= 250 && Clipped < 1);
			}
			else if (Spot.Must == EMust::BeLit)
			{
				Test.TestTrue(*FString::Printf(TEXT("%s is clearly above black"), Spot.Name), Shown >= 40);
			}
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		TWeakObjectPtr<ACameraActor> Camera;
		FString Shots;
		TArray<FSpot> Spots;
		int32 Next = 0;
		/** `-ArchVizQuality=<n>`, for as long as the probe runs (T-602). */
		ArchViz::Tests::FProbeQuality AtQuality;
		double Since = 0;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
		bool bAsked = false;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizIndirectProbeTest, "ArchViz.IndirectProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizIndirectProbeTest::RunTest(const FString&)
{
	FString Shots;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizIndirectShots="), Shots) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing a room (see ue_indirect_probe)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FLookAtSpots(*this, *World, Shots));
	return true;
}

#endif
