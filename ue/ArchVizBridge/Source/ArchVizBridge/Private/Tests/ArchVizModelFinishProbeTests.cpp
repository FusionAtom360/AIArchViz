// SPDX-License-Identifier: MIT
// Models that glow, are cut out and are see-through (T-630), in the running
// game, on the package of xtask's `ue_model_finish_probe`: a closed room with
// three screens, a perforated screen before the second and a tinted sheet
// before the third.
//
// It needs `-game -RenderOffscreen`, `-ArchVizPackage=<dir>` and
// `-ArchVizFinishShots=<dir>`. Otherwise it does nothing.

#include "ArchVizInteractionHelpers.h"
#include "ArchVizModel.h"
#include "ArchVizWaitForWalking.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "AssetCompilingManager.h"
#include "Components/PointLightComponent.h"
#include "Components/PostProcessComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/GameViewportClient.h"
#include "Engine/PointLight.h"
#include "Engine/PostProcessVolume.h"
#include "ImageUtils.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "UnrealClient.h"

namespace
{
	/** Time for the picture to settle after the view or the scene has changed. */
	constexpr double FinishShotPause = 6;
	constexpr double Foot = 30.48;

	/** The meshes drawn with a model master of the name. */
	TArray<UStaticMeshComponent*> Drawn(UWorld& World, const TCHAR* Master)
	{
		TArray<UStaticMeshComponent*> Out;
		for (TObjectIterator<UStaticMeshComponent> It; It; ++It)
		{
			if (It->GetWorld() != &World || !It->IsVisible())
			{
				continue;
			}
			for (int32 I = 0; I < It->GetNumMaterials(); ++I)
			{
				const UMaterialInstanceDynamic* Material = Cast<UMaterialInstanceDynamic>(It->GetMaterial(I));
				if (Material && Material->Parent && Material->Parent->GetName() == Master)
				{
					Out.Add(*It);
					break;
				}
			}
		}
		return Out;
	}

	class FPictureFinishes final : public IAutomationLatentCommand
	{
	public:
		FPictureFinishes(FAutomationTestBase& InTest, UWorld& InWorld, const FString& InShots)
			: Test(InTest), World(&InWorld), Shots(InShots)
		{
		}

		virtual ~FPictureFinishes() override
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
				Cut = Drawn(*World, TEXT("M_ArchVizModelMasked"));
				Blend = Drawn(*World, TEXT("M_ArchVizModelBlend"));
				const TArray<UStaticMeshComponent*> Glow = Drawn(*World, TEXT("M_ArchVizModel"));
				Test.TestEqual(TEXT("three screens glow"), Glow.Num(), 3);
				Test.TestEqual(TEXT("one is cut out"), Cut.Num(), 1);
				Test.TestEqual(TEXT("one is blended"), Blend.Num(), 1);
				if (Glow.Num() != 3 || Cut.Num() != 1 || Blend.Num() != 1)
				{
					return true;
				}
				Stand(*Pawn, FVector(11.5 * Foot, -0.6 * Foot, 160), FVector(11.5 * Foot, -6.5 * Foot, 70));
				Since = Now;
				return false;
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
			if (Now - Since < FinishShotPause)
			{
				return false;
			}
			Since = Now;
			return Run(*Pawn, *Player);
		}

	private:
		static void Stand(AArchVizPawn& Pawn, const FVector& Eye, const FVector& At)
		{
			const FRotator Look = (At - Eye).Rotation();
			Pawn.Stand(Eye, 0, Look.Yaw);
			Pawn.GetController()->SetControlRotation(Look);
			Pawn.UpdatePrompt();
		}

		bool Run(AArchVizPawn& Pawn, APlayerController& Player)
		{
			switch (Step++)
			{
			case 0:
				// As the viewer exposes it, lit by the screens alone.
				Picture(TEXT("1-room-lit-by-the-screens"));
				break;
			case 1:
				Fix();
				break;
			case 2:
				Picture(TEXT("2-screens-on-fixed-exposure"));
				break;
			case 3:
				Luminance(0);
				break;
			case 4:
				Lit = Image;
				Picture(TEXT("3-screens-off-fixed-exposure"));
				break;
			case 5:
			{
				// The floor nearest the eye, which no screen is drawn over.
				const double On = Floor(Lit), Off = Floor(Image);
				Test.AddInfo(FString::Printf(TEXT("floor brightness %.1f with the screens, %.1f without"), On, Off));
				Test.TestTrue(TEXT("the screens light the room"), On > Off * 1.3);
				Luminance(ArchViz::ModelEmissiveNits);
				APointLight* Lamp = World->SpawnActor<APointLight>(FVector(11.5 * Foot, -2.5 * Foot, 230), FRotator::ZeroRotator);
				UPointLightComponent* Light = Lamp->PointLightComponent;
				Light->SetMobility(EComponentMobility::Movable);
				Light->SetIntensityUnits(ELightUnits::Lumens);
				Light->SetIntensity(600);
				Light->SetAttenuationRadius(1500);
				Volume->Destroy();
				break;
			}
			case 6:
				Picture(TEXT("4-all-three-with-a-lamp"));
				break;
			case 7:
				Look(Pawn, *Cut[0], 0);
				break;
			case 8:
				Picture(TEXT("5-cut-out"));
				break;
			case 9:
				// Fixed again, so that hiding a part does not move the exposure.
				Fix();
				break;
			case 10:
				Picture(TEXT("5a-cut-out-compared"));
				break;
			case 11:
				Lit = Image;
				Holes(Player, *Cut[0]);
				Cut[0]->SetVisibility(false);
				break;
			case 12:
				Picture(TEXT("5b-cut-out-hidden"));
				break;
			case 13:
				CompareHoles();
				Cut[0]->SetVisibility(true);
				Volume->Destroy();
				Look(Pawn, *Blend[0], 0);
				break;
			case 14:
				Picture(TEXT("6-blend"));
				break;
			case 15:
				Fix();
				break;
			case 16:
				Picture(TEXT("6a-blend-compared"));
				break;
			case 17:
				Lit = Image;
				Sheet(Player, *Blend[0]);
				Blend[0]->SetVisibility(false);
				break;
			case 18:
				Picture(TEXT("6b-blend-hidden"));
				break;
			case 19:
				CompareSheet();
				Blend[0]->SetVisibility(true);
				Volume->Destroy();
				Look(Pawn, *Cut[0], 130);
				break;
			case 20:
				Picture(TEXT("7-both-from-the-side"));
				break;
			default:
				return true;
			}
			return false;
		}

		/** A manual exposure over the viewer's own. */
		void Fix()
		{
			Volume = World->SpawnActor<APostProcessVolume>();
			Volume->bUnbound = true;
			Volume->Priority = 1000;
			FPostProcessSettings& Settings = Volume->Settings;
			Settings.bOverride_AutoExposureMethod = true;
			Settings.AutoExposureMethod = AEM_Manual;
			Settings.bOverride_AutoExposureApplyPhysicalCameraExposure = true;
			Settings.AutoExposureApplyPhysicalCameraExposure = false;
			Settings.bOverride_AutoExposureBias = true;
			Settings.AutoExposureBias = -6;
		}

		void Luminance(float Value)
		{
			for (UStaticMeshComponent* Component : Drawn(*World, TEXT("M_ArchVizModel")))
			{
				for (int32 I = 0; I < Component->GetNumMaterials(); ++I)
				{
					UMaterialInstanceDynamic* Material = Cast<UMaterialInstanceDynamic>(Component->GetMaterial(I));
					float Now = 0;
					if (Material && Material->GetScalarParameterValue(TEXT("Luminance"), Now))
					{
						Material->SetScalarParameterValue(TEXT("Luminance"), Value);
					}
				}
			}
		}

		/** In front of a part, which stands facing +Y here, `Aside` to one side. */
		static void Look(AArchVizPawn& Pawn, const UStaticMeshComponent& Part, double Aside)
		{
			const FVector Centre = Part.Bounds.Origin + FVector(0, 0, 20);
			Stand(Pawn, Centre + FVector(Aside, 130, 15), Centre);
		}

		/** The front of a part's box at a fraction of its width and height. */
		static bool Screen(APlayerController& Player, const UStaticMeshComponent& Part, double U, double V, FIntPoint& Out)
		{
			const FBox Box = Part.Bounds.GetBox();
			const FVector At(FMath::Lerp(Box.Min.X, Box.Max.X, U), Box.Max.Y, FMath::Lerp(Box.Max.Z, Box.Min.Z, V));
			FVector2D Place;
			if (!Player.ProjectWorldLocationToScreen(At, Place))
			{
				return false;
			}
			Out = FIntPoint(FMath::RoundToInt(Place.X), FMath::RoundToInt(Place.Y));
			return true;
		}

		/** Places in the holes and between them: the image is 128 by 192 with a hole each 32. */
		void Holes(APlayerController& Player, const UStaticMeshComponent& Part)
		{
			for (int32 I = 0; I < 4; ++I)
			{
				for (int32 J = 0; J < 6; ++J)
				{
					FIntPoint At;
					if (Screen(Player, Part, (32 * I + 16) / 128.0, (32 * J + 16) / 192.0, At))
					{
						InHoles.Add(At);
					}
					if (Screen(Player, Part, (32 * I + 31) / 128.0, (32 * J + 31) / 192.0, At))
					{
						Between.Add(At);
					}
				}
			}
		}

		int32 Difference(const FIntPoint& At) const
		{
			if (At.X < 0 || At.Y < 0 || At.X >= Size.X || At.Y >= Size.Y)
			{
				return -1;
			}
			const FColor A = Lit[At.Y * Size.X + At.X], B = Image[At.Y * Size.X + At.X];
			return FMath::Abs(A.R - B.R) + FMath::Abs(A.G - B.G) + FMath::Abs(A.B - B.B);
		}

		/** The screen is brown; what its holes show is the blue-grey room or a screen. */
		void CompareHoles()
		{
			int32 Through = 0, Covered = 0, Holed = 0, Solid = 0;
			const auto Brown = [this](const FIntPoint& At) {
				const FColor Colour = Lit[At.Y * Size.X + At.X];
				return Colour.R > Colour.B + 8 && Colour.R + Colour.G + Colour.B < 450;
			};
			const auto Inside = [this](const FIntPoint& At) {
				return At.X >= 0 && At.Y >= 0 && At.X < Size.X && At.Y < Size.Y;
			};
			for (const FIntPoint& At : InHoles)
			{
				if (Inside(At))
				{
					++Holed;
					Through += !Brown(At);
				}
			}
			for (const FIntPoint& At : Between)
			{
				if (Inside(At))
				{
					++Solid;
					Covered += Brown(At);
				}
			}
			Test.AddInfo(FString::Printf(TEXT("%d of %d holes show through, %d of %d places between cover"),
				Through, Holed, Covered, Solid));
			Test.TestTrue(TEXT("the holes are seen through"), Holed > 6 && Through * 10 >= Holed * 8);
			Test.TestTrue(TEXT("the rest is not"), Solid > 6 && Covered * 10 >= Solid * 8);
		}

		void Sheet(APlayerController& Player, const UStaticMeshComponent& Part)
		{
			// Across the sheet, over the screen behind it.
			for (int32 I = 0; I < 12; ++I)
			{
				FIntPoint At;
				if (Screen(Player, Part, (I + 0.5) / 12, 0.45, At))
				{
					InHoles.Add(At);
				}
			}
			InHoles.RemoveAt(0, InHoles.Num() - 12);
		}

		/** The sheet tints what is behind it and still shows it. */
		void CompareSheet()
		{
			int32 Tinted = 0;
			double Least = 255 * 3, Most = 0;
			for (const FIntPoint& At : InHoles)
			{
				Tinted += Difference(At) > 6;
				const FColor With = Lit[At.Y * Size.X + At.X];
				const double Value = With.R + With.G + With.B;
				Least = FMath::Min(Least, Value);
				Most = FMath::Max(Most, Value);
			}
			Test.AddInfo(FString::Printf(TEXT("%d of %d places tinted, brightness %.0f to %.0f through the sheet"),
				Tinted, InHoles.Num(), Least, Most));
			Test.TestTrue(TEXT("the sheet is there"), Tinted > 6);
			Test.TestTrue(TEXT("and what is behind shows through it"), Most - Least > 60);
		}

		/** The mean of the lowest eighth of a picture. */
		double Floor(const TArray<FColor>& Colors) const
		{
			double Sum = 0;
			const int32 From = Size.X * (Size.Y - Size.Y / 8);
			for (int32 I = From; I < Colors.Num(); ++I)
			{
				Sum += Colors[I].R + Colors[I].G + Colors[I].B;
			}
			return Colors.Num() > From ? Sum / (3 * (Colors.Num() - From)) : 0;
		}

		void Picture(const FString& Name)
		{
			Shot = Name;
			Pixels.Reset();
			FScreenshotRequest::RequestScreenshot(false);
		}

		void Save()
		{
			for (FColor& Color : Pixels)
			{
				Color.A = 255;
			}
			Image = Pixels;
			FImageUtils::SaveImageByExtension(
				*(Shots / (Shot + TEXT(".png"))), FImageView(Pixels.GetData(), Size.X, Size.Y));
			Shot.Empty();
			Pixels.Reset();
		}

		FAutomationTestBase& Test;
		TWeakObjectPtr<UWorld> World;
		FString Shots;
		TArray<UStaticMeshComponent*> Cut, Blend;
		APostProcessVolume* Volume = nullptr;
		TArray<FIntPoint> InHoles, Between;
		int32 Step = 0;
		double Since = 0;
		FString Shot;
		FDelegateHandle Captured;
		TArray<FColor> Pixels, Image, Lit;
		FIntPoint Size = FIntPoint::ZeroValue;
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizModelFinishProbeTest, "ArchViz.ModelFinishShots",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizModelFinishProbeTest::RunTest(const FString&)
{
	FString Shots;
	UWorld* World = GEngine->GameViewport ? GEngine->GameViewport->GetWorld() : nullptr;
	if (!World || !FParse::Value(FCommandLine::Get(), TEXT("ArchVizFinishShots="), Shots))
	{
		AddInfo(TEXT("skipped: run with -game -ArchVizFinishShots=<dir>"));
		return true;
	}
	ADD_LATENT_AUTOMATION_COMMAND(FArchVizWaitForWalking(World));
	ADD_LATENT_AUTOMATION_COMMAND(FPictureFinishes(*this, *World, Shots));
	return true;
}

#endif
