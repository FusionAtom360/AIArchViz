// SPDX-License-Identifier: MIT
// Every state of the loading screen in the running game (T-605, mockups 28 to
// 30), pictured with the screen's UI. The probe stops the pawn's own frames and
// drives the screen itself, so each state holds while it is pictured.
//
// It needs `-game -RenderOffscreen`, the package of
// `cargo test -p archviz-xtask -- --ignored ue_loading_probe` as
// `-ArchVizPackage=<dir>`, a copy of it without one mesh as
// `-ArchVizBrokenPackage=<dir>` with the missing file's path as
// `-ArchVizBrokenFile=<file>`, and `-ArchVizLoadingShots=<dir>`. Otherwise it
// does nothing.

#include "ArchVizInteractionHelpers.h"
#include "ArchVizWaitForWalking.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "../ArchVizLoadingScreen.h"
#include "ArchVizLoading.h"
#include "AssetCompilingManager.h"
#include "Engine/GameViewportClient.h"
#include "ImageUtils.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

namespace
{
	using ArchViz::EScreen;
	using ArchViz::ELoadStep;

	/** From a change of the screen to its picture. */
	constexpr double LoadingPause = 1;

	class FPictureLoading final : public IAutomationLatentCommand
	{
	public:
		FPictureLoading(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots, const FString& InPackage,
			const FString& InBroken, const FString& InFile)
			: Test(InTest), World(&InWorld), Shots(InShots), Package(InPackage), Broken(InBroken), File(InFile)
		{
		}

		virtual ~FPictureLoading() override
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
				Pawn->StepSeconds = 0;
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
			if (Now - Since < LoadingPause)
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
			{
				// Unreal's startup, drawn by the widget it uses.
				Startup = SNew(SArchVizLoading);
				ArchViz::FScreen Screen;
				Screen.State = EScreen::Starting;
				Startup->Show(Screen);
				World->GetGameViewport()->AddViewportWidgetContent(Startup.ToSharedRef(), 30);
				Picture(TEXT("1-starting"));
				break;
			}
			case 1:
				World->GetGameViewport()->RemoveViewportWidgetContent(Startup.ToSharedRef());
				Pawn.StartScreen(Package);
				Picture(TEXT("2-reading"));
				break;
			case 2:
				Until(Pawn, ELoadStep::Models, 2);
				Picture(TEXT("3-models"));
				break;
			case 3:
				Until(Pawn, ELoadStep::Building, 9);
				Picture(TEXT("4-building"));
				break;
			case 4:
				while (Pawn.GetScreen().State == EScreen::Loading)
				{
					Pawn.UpdateScreen(0.05f);
				}
				Test.TestEqual(TEXT("settling"), Pawn.GetScreen().State, EScreen::Settling);
				break;
			case 5:
				// A second later the scene behind the block is drawn and lit.
				Picture(TEXT("5-settling"));
				break;
			case 6:
				while (Pawn.GetScreen().State == EScreen::Settling)
				{
					Pawn.UpdateScreen(0.05f);
				}
				break;
			case 7:
				Picture(TEXT("8-walking"));
				break;
			case 8:
				Pawn.StartScreen(Broken);
				while (Pawn.GetScreen().State == EScreen::Loading)
				{
					Pawn.UpdateScreen(0.05f);
				}
				Test.TestEqual(TEXT("failed"), Pawn.GetScreen().State, EScreen::Failed);
				Picture(TEXT("6-failed"));
				break;
			case 9:
				Test.TestTrue(TEXT("fixed"),
					IFileManager::Get().Copy(*(Broken / File), *(Package / File)) == COPY_OK);
				Pawn.ReloadScene();
				while (Pawn.GetScreen().State == EScreen::Loading)
				{
					Pawn.UpdateScreen(0.05f);
				}
				Test.TestEqual(TEXT("loaded after R"), Pawn.GetScreen().State, EScreen::Settling);
				while (Pawn.GetScreen().State == EScreen::Settling)
				{
					Pawn.UpdateScreen(0.05f);
				}
				break;
			case 10:
				Pawn.StartScreen(FString());
				Picture(TEXT("7-no-package"));
				break;
			default:
				Pawn.SetActorTickEnabled(true);
				return true;
			}
			return false;
		}

		/** Steps until the part `Part` has `Done` done, or half of it when it has fewer. */
		void Until(AArchVizPawn& Pawn, ELoadStep Part, int32 Done)
		{
			while (Pawn.GetScreen().State == EScreen::Loading)
			{
				const ArchViz::FLoadProgress& Progress = Pawn.GetScreen().Progress;
				if (Progress.Step == Part && Progress.Done >= FMath::Min(Done, Progress.Total / 2))
				{
					return;
				}
				if (Progress.Step > Part)
				{
					break;
				}
				Pawn.UpdateScreen(0.05f);
			}
			Test.AddError(TEXT("the part was not seen"));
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
		FString Broken;
		FString File;
		TSharedPtr<SArchVizLoading> Startup;
		int32 Step = 0;
		double Since = 0;
		FString Shot;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLoadingProbeTest, "ArchViz.LoadingProbe",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizLoadingProbeTest::RunTest(const FString&)
{
	FString Shots, Package, Broken, File;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizLoadingShots="), Shots) ||
		!FParse::Value(FCommandLine::Get(), TEXT("ArchVizPackage="), Package) ||
		!FParse::Value(FCommandLine::Get(), TEXT("ArchVizBrokenPackage="), Broken) ||
		!FParse::Value(FCommandLine::Get(), TEXT("ArchVizBrokenFile="), File) || !World)
	{
		AddInfo(TEXT("skipped: not a game showing the room (see ue_loading_probe)"));
		return true;
	}
	AddExpectedError(TEXT("cannot read"), EAutomationExpectedErrorFlags::Contains, 0);
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FPictureLoading(*this, *World, Shots, Package, Broken, File));
	return true;
}

#endif
