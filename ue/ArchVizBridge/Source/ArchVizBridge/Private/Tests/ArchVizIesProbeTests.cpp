// SPDX-License-Identifier: MIT
// A light on a wall as the running build shows it, with no sky (T-643): the
// pictures the owner compares, and proof that a packaged build makes the
// profile's texture at run time.
//
// It needs a game showing a package whose first light stands by a wall to its
// north, as `-ArchVizPackage=<dir>`, and `-ArchVizIesShot=<png file>`.
// Otherwise it does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizViewer.h"
#include "ArchVizWaitForWalking.h"
#include "Camera/CameraActor.h"
#include "Camera/CameraComponent.h"
#include "Components/LocalLightComponent.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/TextureLightProfile.h"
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
	/** Time for Lumen to settle on the view. */
	constexpr double IesSettle = 10;

	/** The luminance the picture is exposed for, in cd/m2, so two compare. */
	constexpr float IesExposure = 60;

	class FShootLight final : public IAutomationLatentCommand
	{
	public:
		FShootLight(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InFile)
			: Test(InTest), World(&InWorld), File(InFile)
		{
		}

		virtual ~FShootLight() override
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
			if (!Camera.IsValid())
			{
				return !Look(*Player);
			}
			if (FPlatformTime::Seconds() - Since < IesSettle)
			{
				return false;
			}
			if (!bAsked)
			{
				FScreenshotRequest::RequestScreenshot(false);
				bAsked = true;
				return false;
			}
			if (Pixels.IsEmpty())
			{
				if (FPlatformTime::Seconds() - Since < 4 * IesSettle)
				{
					return false;
				}
				Test.AddError(TEXT("no screenshot"));
				return true;
			}
			for (FColor& Color : Pixels)
			{
				Color.A = 255;
			}
			Test.TestTrue(TEXT("saved"),
				FImageUtils::SaveImageByExtension(*File, FImageView(Pixels.GetData(), Size.X, Size.Y)));
			return true;
		}

	private:
		bool Look(APlayerController& Player)
		{
			TActorIterator<AArchVizViewer> Found(World.Get());
			if (!Found || Found->Loaded().Scene.Lights.IsEmpty())
			{
				Test.AddError(TEXT("no viewer with a light"));
				return false;
			}
			const ArchViz::FLoadResult& Loaded = Found->Loaded();
			const ArchViz::FLight& Light = Loaded.Scene.Lights[0];
			const ULocalLightComponent* Component = Cast<ULocalLightComponent>(Loaded.Lights.FindRef(Light.Id));
			if (!Component)
			{
				Test.AddError(TEXT("the light has no component"));
				return false;
			}
			const FString Line = FString::Printf(
				TEXT("IesProbe: %s, lumens %.0f, profile %s, multiplier %.2f, listed %s"),
				*Component->GetClass()->GetName(), Component->Intensity,
				Component->IESTexture ? TEXT("yes") : TEXT("no"),
				Component->IESTexture ? Component->IESTexture->TextureMultiplier : 0.f,
				Loaded.Proposed.ContainsByPredicate([](const FString& L) { return L.Contains(TEXT("IES")); })
					? TEXT("yes")
					: TEXT("no"));
			Test.AddInfo(Line);
			UE_LOG(LogTemp, Display, TEXT("%s"), *Line);
			// Lit by the fixture alone.
			for (TActorIterator<AActor> Actor(World.Get()); Actor; ++Actor)
			{
				if (Actor->ActorHasTag(TEXT("ArchVizSky")))
				{
					Actor->Destroy();
				}
			}
			Camera = World->SpawnActor<ACameraActor>();
			UCameraComponent* Lens = Camera->GetCameraComponent();
			Lens->bConstrainAspectRatio = false;
			Lens->SetFieldOfView(80);
			Lens->PostProcessSettings.bOverride_AutoExposureMinBrightness = true;
			Lens->PostProcessSettings.bOverride_AutoExposureMaxBrightness = true;
			Lens->PostProcessSettings.AutoExposureMinBrightness = IesExposure;
			Lens->PostProcessSettings.AutoExposureMaxBrightness = IesExposure;
			// UE's Y is south. From the south, looking north at the wall.
			const FVector From(Light.Position.X, Light.Position.Y + 260, 140);
			const FVector At(Light.Position.X, Light.Position.Y - 30, 130);
			Camera->SetActorLocationAndRotation(From, (At - From).Rotation());
			Player.SetViewTarget(Camera.Get());
			Captured = UGameViewportClient::OnScreenshotCaptured().AddLambda(
				[this](int32 Width, int32 Height, const TArray<FColor>& Colors) {
					Size = FIntPoint(Width, Height);
					Pixels = Colors;
				});
			Since = FPlatformTime::Seconds();
			return true;
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		TWeakObjectPtr<ACameraActor> Camera;
		FString File;
		double Since = 0;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
		bool bAsked = false;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizIesProbeTest, "ArchViz.IesProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizIesProbeTest::RunTest(const FString&)
{
	FString File;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizIesShot="), File) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing a lit wall (give -ArchVizIesShot)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FShootLight(*this, *World, File));
	return true;
}

#endif
