// SPDX-License-Identifier: MIT
// Every door of a package in the running game (T-626), pictured closed, half
// way and open from in front of it, on the side given by the sign of the shot.
//
// It needs `-game -RenderOffscreen`, `-ArchVizPackage=<dir>` and
// `-ArchVizDoorShots=<dir>`. Otherwise it does nothing.

#include "ArchVizInteractionHelpers.h"
#include "ArchVizWaitForWalking.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "AssetCompilingManager.h"
#include "Components/BoxComponent.h"
#include "Components/CapsuleComponent.h"
#include "Engine/GameViewportClient.h"
#include "ImageUtils.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

namespace
{
	/** Time for the picture to settle after the view or a door has moved. */
	constexpr double DoorShotPause = 4;

	class FPictureDoors final : public IAutomationLatentCommand
	{
	public:
		FPictureDoors(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots)
			: Test(InTest), World(&InWorld), Shots(InShots)
		{
		}

		virtual ~FPictureDoors() override
		{
			UGameViewportClient::OnScreenshotCaptured().Remove(Captured);
		}

		virtual bool Update() override
		{
			APlayerController* Player = World.IsValid() ? World->GetFirstPlayerController() : nullptr;
			AArchVizPawn* Pawn = Player ? Player->GetPawn<AArchVizPawn>() : nullptr;
			AArchVizViewer* Viewer = nullptr;
			for (TActorIterator<AArchVizViewer> It(World.Get()); It; ++It)
			{
				Viewer = *It;
			}
			if (!Pawn || !Viewer)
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
				Viewer->Loaded().Doors.GetKeys(Doors);
				Doors.Sort();
				Since = Now;
				Test.AddInfo(FString::Printf(TEXT("%d doors"), Doors.Num()));
				return Doors.IsEmpty();
			}
			if (!Shot.IsEmpty())
			{
				if (Pixels.IsEmpty())
				{
					if (Now - Since > 60)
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
			if (Now - Since < DoorShotPause)
			{
				return false;
			}
			Since = Now;
			return Run(*Pawn, *Viewer);
		}

	private:
		/** Per door and side: stand and picture, closed, half way and open. */
		bool Run(AArchVizPawn& Pawn, AArchVizViewer& Viewer)
		{
			const int32 Door = Step / 12, Part = Step % 12;
			if (Door >= Doors.Num())
			{
				return true;
			}
			++Step;
			const FString& Id = Doors[Door];
			const ArchViz::FPlacedDoor& Placed = Viewer.Loaded().Doors.FindChecked(Id);
			const double Side = Part < 6 ? 1 : -1;
			const FString Name = FString::Printf(TEXT("%s-%s"), *Id.Left(8), Part < 6 ? TEXT("a") : TEXT("b"));
			FString Status;
			switch (Part % 6)
			{
			case 0:
			{
				// In front of the closed leaves, to one side of square on.
				FBox Box(ForceInit);
				for (const UBoxComponent* Leaf : Placed.Boxes)
				{
					Box += Leaf->Bounds.GetBox();
				}
				const FVector Centre = Box.GetCenter();
				const FVector Size3 = Box.GetSize();
				const FVector Out = Size3.X < Size3.Y ? FVector(Side, 0, 0) : FVector(0, Side, 0);
				const FVector Along(Out.Y, Out.X, 0);
				const double Back = FMath::Max(260.0, FMath::Max(Size3.X, Size3.Y) * 1.3);
				FVector Eye = Centre + Out * Back + Along.GetAbs() * 80;
				Eye.Z = 165;
				const FRotator Look = (Centre - Eye).Rotation();
				Pawn.Stand(Eye, 0, Look.Yaw);
				Pawn.GetController()->SetControlRotation(Look);
				Pawn.UpdatePrompt();
				break;
			}
			case 1:
				Picture(Name + TEXT("-1-closed"));
				break;
			case 2:
				// The door is moved here, and pictured once the frames have settled.
				Viewer.SetActorTickEnabled(false);
				Viewer.Cycle(TEXT("door:") + Id, Status);
				Viewer.MoveDoors(ArchViz::DoorSeconds / 2);
				break;
			case 3:
				Picture(Name + TEXT("-2-half"));
				break;
			case 4:
				Viewer.MoveDoors(2 * ArchViz::DoorSeconds);
				Test.AddInfo(FString::Printf(TEXT("%s: %.2f of the way open"), *Name, Placed.At));
				break;
			default:
				Picture(Name + TEXT("-3-open"));
				CloseNext = Id;
				break;
			}
			return false;
		}

		void Picture(const FString& Name)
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
				*(Shots / (Shot + TEXT(".png"))), FImageView(Pixels.GetData(), Size.X, Size.Y));
			Shot.Empty();
			Pixels.Reset();
			for (TActorIterator<AArchVizViewer> It(World.Get()); It && !CloseNext.IsEmpty(); ++It)
			{
				FString Status;
				It->Cycle(TEXT("door:") + CloseNext, Status);
				It->MoveDoors(2 * ArchViz::DoorSeconds);
				CloseNext.Empty();
			}
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		FString Shots;
		TArray<FString> Doors;
		FString CloseNext;
		int32 Step = 0;
		double Since = 0;
		FString Shot;
		FDelegateHandle Captured;
		TArray<FColor> Pixels;
		FIntPoint Size = FIntPoint::ZeroValue;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizDoorShotsProbeTest, "ArchViz.DoorShots",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizDoorShotsProbeTest::RunTest(const FString&)
{
	FString Shots;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizDoorShots="), Shots) || !World)
	{
		AddInfo(TEXT("skipped: not a game asked for door pictures"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FPictureDoors(*this, *World, Shots));
	return true;
}

#endif
