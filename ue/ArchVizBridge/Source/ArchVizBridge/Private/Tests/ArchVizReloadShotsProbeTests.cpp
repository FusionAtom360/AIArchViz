// SPDX-License-Identifier: MIT
// Every state of a reload in the running game (T-670, mockup 32), pictured
// with its UI. The probe stops the pawn's own frames and drives the reload
// itself, so each state holds while it is pictured.
//
// It needs `-game -RenderOffscreen`, the package of
// `cargo test -p archviz-xtask -- --ignored ue_reload_shots` as
// `-ArchVizPackage=<dir>`, a scratch copy it may break, and
// `-ArchVizReloadShots=<dir>`. Otherwise it does nothing.

#include "ArchVizInteractionHelpers.h"
#include "ArchVizWaitForWalking.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizLoading.h"
#include "AssetCompilingManager.h"
#include "Engine/GameViewportClient.h"
#include "ImageUtils.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

namespace
{
	using ArchViz::ELoadStep;

	/** From a change of the screen to its picture. */
	constexpr double ShotPause = 1;

	class FPictureReload final : public IAutomationLatentCommand
	{
	public:
		FPictureReload(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots, const FString& InPackage)
			: Test(InTest), World(&InWorld), Shots(InShots), Package(InPackage)
		{
		}

		virtual ~FPictureReload() override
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
				Pawn->SetActorTickEnabled(false);
				Pawn->ReloadStepSeconds = 0;
				FFileHelper::LoadFileToString(Scene, *(Package / TEXT("scene.json")));
				FFileHelper::LoadFileToString(Manifest, *(Package / TEXT("manifest.sha256")));
				Since = Now;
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
				return false;
			}
			if (Now - Since < ShotPause)
			{
				return false;
			}
			const bool bDone = Run(*Pawn);
			Since = Now;
			return bDone;
		}

	private:
		bool Run(AArchVizPawn& Pawn)
		{
			switch (Step++)
			{
			case 0:
				Pawn.ReloadScene();
				Picture(TEXT("1-reading"));
				break;
			case 1:
				Until(Pawn, ELoadStep::Models, 2);
				Picture(TEXT("2-models"));
				break;
			case 2:
				Until(Pawn, ELoadStep::Building, 9);
				Picture(TEXT("3-building"));
				break;
			case 3:
				Finish(Pawn);
				Picture(TEXT("4-done"));
				break;
			case 4:
				IFileManager::Get().Delete(*(Package / TEXT("manifest.sha256")));
				Pawn.ReloadScene();
				Pawn.UpdateReload(0.05f);
				Pawn.UpdateReload(0.05f);
				Picture(TEXT("5-writing"));
				break;
			case 5:
				Pawn.UpdateReload(10);
				Restore(TEXT("{"));
				Pawn.ReloadScene();
				Finish(Pawn);
				Picture(TEXT("6-failed"));
				break;
			case 6:
				Restore(Scene);
				// A menu has no size of its own until it has been drawn once.
				Pawn.SetMenuOpen(true);
				break;
			case 7:
				Pawn.ReloadScene();
				Until(Pawn, ELoadStep::Building, 9);
				Picture(TEXT("7-menu-reloading"));
				break;
			case 8:
				Finish(Pawn);
				Picture(TEXT("8-menu-done"));
				break;
			case 9:
				Restore(TEXT("{"));
				Pawn.ReloadScene();
				Finish(Pawn);
				Picture(TEXT("9-menu-failed"));
				break;
			default:
				Restore(Scene);
				Pawn.SetMenuOpen(false);
				Pawn.SetActorTickEnabled(true);
				return true;
			}
			return false;
		}

		/** Puts the manifest back, with `Json` as scene.json. */
		void Restore(const FString& Json)
		{
			const auto As = FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM;
			Test.TestTrue(TEXT("rewritten"),
				FFileHelper::SaveStringToFile(Json, *(Package / TEXT("scene.json")), As) &&
					FFileHelper::SaveStringToFile(Manifest, *(Package / TEXT("manifest.sha256")), As));
		}

		/** Steps until the part `Part` has `Done` done, or half of it when it has fewer. */
		void Until(AArchVizPawn& Pawn, ELoadStep Part, int32 Done)
		{
			while (Pawn.Reloading())
			{
				const ArchViz::FScreen* Reload = Pawn.GetReload();
				if (Reload && Reload->Progress.Step == Part && Reload->Progress.Done >= FMath::Min(Done, Reload->Progress.Total / 2))
				{
					return;
				}
				Pawn.UpdateReload(0.05f);
			}
			Test.AddError(TEXT("the part was not seen"));
		}

		void Finish(AArchVizPawn& Pawn)
		{
			ArchViz::Tests::Interaction::Finish(Pawn);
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
			FImageUtils::SaveImageByExtension(*(Shots / FString::Printf(TEXT("%s-%d.png"), *Shot, Size.Y)),
				FImageView(Pixels.GetData(), Size.X, Size.Y));
			Test.AddInfo(FString::Printf(TEXT("%s: %d x %d"), *Shot, Size.X, Size.Y));
			Shot.Empty();
			Pixels.Reset();
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		FString Shots;
		FString Package;
		FString Scene;
		FString Manifest;
		int32 Step = 0;
		double Since = 0;
		FString Shot;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadShotsProbeTest, "ArchViz.ReloadShots",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizReloadShotsProbeTest::RunTest(const FString&)
{
	FString Shots, Package;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizReloadShots="), Shots) ||
		!FParse::Value(FCommandLine::Get(), TEXT("ArchVizPackage="), Package) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing the room (see ue_reload_shots)"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FPictureReload(*this, *World, Shots, Package));
	return true;
}

#endif
