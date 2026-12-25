// SPDX-License-Identifier: MIT
// The fixture room rendered with no sky (T-561): the fixtures light it, their
// lenses glow and go dark with them, and the glow does not light the room a
// second time.
//
// It reads the main view of a running game and needs `-game -RenderOffscreen`,
// the fixture room as `-ArchVizPackage=<dir>` and `-ArchVizFixtureShots=<dir>`,
// which `cargo test -p archviz-xtask -- --ignored ue_fixture_probe` gives.
// Otherwise it does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizViewer.h"
#include "ArchVizWaitForWalking.h"
#include "AssetCompilingManager.h"
#include "Camera/CameraActor.h"
#include "Camera/CameraComponent.h"
#include "Components/LightComponent.h"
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
	/** Time for Lumen to settle on a new view. */
	constexpr double FixtureSettle = 8;

	/**
	 * The average luminance, in candelas per square meter, every measured view
	 * is exposed for, so they compare.
	 */
	constexpr float FixedExposure = 600;

	/** A point of the room in the document's feet; the world's Y is the document's south. */
	FVector At(double X, double Y, double Z)
	{
		return FVector(X, -Y, Z) * 30.48;
	}

	/** What the room shows in a view. */
	enum class EState
	{
		On,
		/** The lights on, the lenses and tubes not glowing. */
		NoGlow,
		Off
	};

	struct FView
	{
		const TCHAR* Name;
		EState State;
		FVector Point;
		FVector From;
		float Fov;
		/** Automatic exposure, for a picture; otherwise the fixed one. */
		bool bPicture;
	};

	/** Shows each view in turn and reads the middle of the screen. */
	class FLookAtFixtures final : public IAutomationLatentCommand
	{
	public:
		FLookAtFixtures(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots)
			: Test(InTest), World(&InWorld), Shots(InShots)
		{
		}

		virtual ~FLookAtFixtures() override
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
			if (Views.IsEmpty())
			{
				return !Start(*Player);
			}
			if (FPlatformTime::Seconds() - Since < FixtureSettle)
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
				if (FPlatformTime::Seconds() - Since < 4 * FixtureSettle)
				{
					return false;
				}
				Test.AddError(TEXT("no screenshot"));
				return true;
			}
			Read(Views[Next]);
			if (++Next == Views.Num())
			{
				Check();
				return true;
			}
			Look(*Player);
			return false;
		}

	private:
		bool Start(APlayerController& Player)
		{
			TActorIterator<AArchVizViewer> Found(World.Get());
			if (!Found || Found->Loaded().Glows.IsEmpty())
			{
				Test.AddError(TEXT("no viewer with fixtures"));
				return false;
			}
			Viewer = *Found;
			// Lit by the fixtures alone.
			for (TActorIterator<AActor> Actor(World.Get()); Actor; ++Actor)
			{
				if (Actor->ActorHasTag(TEXT("ArchVizSky")))
				{
					Actor->Destroy();
				}
			}
			// The 6 in can is at 3, 4 ft and the two tube strip at 16, 4 ft.
			const FVector Can = At(3, 4, 0);
			const FVector Lens = At(3, 4, 9);
			const FVector Wall = At(14, 7.75, 4);
			for (const EState State : { EState::On, EState::NoGlow, EState::Off })
			{
				Views.Add({ TEXT("floor-under-can"), State, Can, Can + At(0, -1, 5), 90, false });
				Views.Add({ TEXT("floor-under-strip"), State, At(16, 4, 0), At(16, 3, 5), 90, false });
				Views.Add({ TEXT("wall"), State, Wall, At(14, 2, 5), 90, false });
				Views.Add({ TEXT("wall-and-strip"), State, At(17, 7, 7.5), At(11, 1, 4), 90, false });
				Views.Add({ TEXT("can-lens"), State, Lens, At(3, 2, 4), 20, false });
			}
			Views.Add({ TEXT("room"), EState::On, At(14, 4, 5), At(1, 2, 5.5), 90, true });
			Views.Add({ TEXT("ceiling"), EState::On, At(6, 5, 9), At(13, 1, 3), 90, true });
			Views.Add({ TEXT("hung-strip"), EState::On, At(4, 12, 7), At(6, 7, 5), 90, true });
			Views.Add({ TEXT("cans"), EState::On, At(7, 4, 9), At(7, 1, 4.5), 75, true });
			Camera = World->SpawnActor<ACameraActor>();
			Camera->GetCameraComponent()->bConstrainAspectRatio = false;
			Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
				[this](int32 Width, int32 Height, const TArray<FColor>& Colors) {
					Size = FIntPoint(Width, Height);
					Pixels = Colors;
				});
			Look(Player);
			// The editor compiles a shader when it is first drawn: let that end,
			// and give the first view as long again.
			FAssetCompilingManager::Get().FinishAllCompilation();
			Since = FPlatformTime::Seconds() + FixtureSettle;
			return true;
		}

		/** Sets every light and glow to the view's state. */
		void Show(EState State)
		{
			const ArchViz::FLoadResult& Loaded = Viewer->Loaded();
			for (const ArchViz::FLight& Light : Loaded.Scene.Lights)
			{
				if (ULightComponent* Component = Loaded.Lights.FindRef(Light.Id))
				{
					Component->SetVisibility(State != EState::Off);
				}
				if (const ArchViz::FGlow* Glow = Loaded.Glows.Find(Light.Id))
				{
					ArchViz::SetGlow(*Glow, Light.Lumens, Light.Kelvin, State == EState::On);
				}
			}
		}

		void Look(APlayerController& Player)
		{
			const FView& View = Views[Next];
			Show(View.State);
			UCameraComponent* Lens = Camera->GetCameraComponent();
			Lens->SetFieldOfView(View.Fov);
			Lens->PostProcessSettings.bOverride_AutoExposureMinBrightness = !View.bPicture;
			Lens->PostProcessSettings.bOverride_AutoExposureMaxBrightness = !View.bPicture;
			Lens->PostProcessSettings.AutoExposureMinBrightness = FixedExposure;
			Lens->PostProcessSettings.AutoExposureMaxBrightness = FixedExposure;
			// A lit lens near the middle would bloom into what is measured, which
			// is glare and not light on the room.
			Lens->PostProcessSettings.bOverride_BloomIntensity = !View.bPicture;
			Lens->PostProcessSettings.BloomIntensity = 0;
			Camera->SetActorLocationAndRotation(View.From, (View.Point - View.From).Rotation());
			Player.SetViewTarget(Camera.Get());
			Since = FPlatformTime::Seconds();
			bAsked = false;
		}

		void Read(const FView& View)
		{
			if (Size.X < 20 || Size.Y < 20 || Pixels.Num() != Size.X * Size.Y)
			{
				Test.AddError(TEXT("cannot read the screen"));
				return;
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
			const TCHAR* State = View.State == EState::On ? TEXT("on")
				: View.State == EState::NoGlow ? TEXT("noglow")
											   : TEXT("off");
			const FString Name = FString::Printf(TEXT("%s-%s"), View.Name, State);
			Shown.Add(Name, Sum / Count);
			int32 White = 0;
			for (const FColor& Color : Pixels)
			{
				White += Color.R >= 254 && Color.G >= 254 && Color.B >= 254;
			}
			Clipped.Add(Name, 100.0 * White / Pixels.Num());
			const FString Line = FString::Printf(TEXT("FixtureProbe %s: shown %.1f of 255, %.2f%% of the screen clipped"),
				*Name, Sum / Count, Clipped.FindRef(Name));
			Test.AddInfo(Line);
			UE_LOG(LogTemp, Display, TEXT("%s"), *Line);
			for (FColor& Color : Pixels)
			{
				Color.A = 255;
			}
			FImageUtils::SaveImageByExtension(*(Shots / Name + TEXT(".png")),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
		}

		void Check()
		{
			for (const TCHAR* View : { TEXT("floor-under-can"), TEXT("floor-under-strip"), TEXT("wall"),
					 TEXT("wall-and-strip") })
			{
				const double On = Shown.FindRef(FString(View) + TEXT("-on"));
				const double NoGlow = Shown.FindRef(FString(View) + TEXT("-noglow"));
				const double Off = Shown.FindRef(FString(View) + TEXT("-off"));
				Test.TestTrue(*FString::Printf(TEXT("%s is lit by the fixtures"), View), On > Off + 30);
				// White in every view would compare nothing.
				Test.TestTrue(*FString::Printf(TEXT("%s is not washed out"), View), On < 250);
				// The light is the light component's: the glow adds little.
				Test.TestTrue(*FString::Printf(TEXT("%s is not lit twice"), View), On - NoGlow < 10);
			}
			const double On = Shown.FindRef(TEXT("can-lens-on"));
			Test.TestTrue(TEXT("the lens glows"), On > 220);
			// The room with the fixtures on must be readable, not white, at the
			// viewer's own exposure.
			Test.TestTrue(TEXT("the room is not washed out"), Clipped.FindRef(TEXT("room-on")) < 5);
			Test.TestTrue(TEXT("the lens darkens"), On - Shown.FindRef(TEXT("can-lens-off")) > 100);
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		TWeakObjectPtr<ACameraActor> Camera;
		TWeakObjectPtr<AArchVizViewer> Viewer;
		FString Shots;
		TArray<FView> Views;
		TMap<FString, double> Shown;
		/** The percentage of each view's screen at white. */
		TMap<FString, double> Clipped;
		int32 Next = 0;
		double Since = 0;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
		bool bAsked = false;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizFixtureProbeTest, "ArchViz.FixtureProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizFixtureProbeTest::RunTest(const FString&)
{
	FString Shots;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizFixtureShots="), Shots) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing the fixture room (see ue_fixture_probe)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FLookAtFixtures(*this, *World, Shots));
	return true;
}

#endif
