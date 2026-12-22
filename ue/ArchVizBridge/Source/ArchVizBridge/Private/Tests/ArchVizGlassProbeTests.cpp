// SPDX-License-Identifier: MIT
// The lit probe behind a window (T-557; request 2, "glass allows light in"):
// the floor where the T-405b sun comes through a window reads brighter than
// in the same room with the wall closed.
//
// It renders, so it needs `-RenderOffscreen` and the two packages of
// `-ArchVizGlassRooms=<dir>` (`window/` and `wall/`), which
// `cargo test -p archviz-xtask -- --ignored ue_glass_probe` writes.
// `-ArchVizGlassShots=<dir>` saves pictures of the window too. Without the
// rooms, or without a renderer, it does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "AssetCompilingManager.h"
#include "Components/SceneCaptureComponent2D.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/DirectionalLight.h"
#include "Engine/TextureRenderTarget2D.h"
#include "ImageUtils.h"
#include "Misc/App.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "TextureResource.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	/** A capture of the world from `At` looking at `Toward`, settled over a few frames. */
	UTextureRenderTarget2D* Capture(UWorld& World, const FVector& At, const FVector& Toward, float Fov,
		FIntPoint Size, bool bPicture)
	{
		AActor* Holder = World.SpawnActor<AActor>();
		USceneCaptureComponent2D* Camera = NewObject<USceneCaptureComponent2D>(Holder);
		UTextureRenderTarget2D* Target = NewObject<UTextureRenderTarget2D>(Holder);
		Target->InitCustomFormat(Size.X, Size.Y, bPicture ? PF_B8G8R8A8 : PF_FloatRGBA, !bPicture);
		Camera->TextureTarget = Target;
		Camera->CaptureSource = bPicture ? SCS_FinalColorLDR : SCS_SceneColorHDR;
		Camera->FOVAngle = Fov;
		Camera->bCaptureEveryFrame = false;
		Camera->bCaptureOnMovement = false;
		Camera->bAlwaysPersistRenderingState = true;
		// Light and reflect as the viewer does: a capture has Lumen and ray
		// tracing off, and the runtime meshes have no distance fields.
		Camera->bUseRayTracingIfEnabled = true;
		FPostProcessSettings& Post = Camera->PostProcessSettings;
		Post.bOverride_DynamicGlobalIlluminationMethod = true;
		Post.DynamicGlobalIlluminationMethod = EDynamicGlobalIlluminationMethod::Lumen;
		Post.bOverride_ReflectionMethod = true;
		Post.ReflectionMethod = EReflectionMethod::Lumen;
		Post.bOverride_LumenFrontLayerTranslucencyReflections = true;
		Post.LumenFrontLayerTranslucencyReflections = true;
		Camera->PostProcessBlendWeight = 1;
		// The same exposure in both rooms: the dark one must not be brightened.
		if (!bPicture)
		{
			Camera->PostProcessSettings.bOverride_AutoExposureMethod = true;
			Camera->PostProcessSettings.AutoExposureMethod = AEM_Manual;
		}
		Camera->RegisterComponentWithWorld(&World);
		Camera->SetWorldLocationAndRotation(At, (Toward - At).Rotation());
		for (int32 I = 0; I < (bPicture ? 64 : 16); ++I)
		{
			World.Tick(LEVELTICK_All, 1.f / 30);
			World.SendAllEndOfFrameUpdates();
			Camera->CaptureScene();
			// The editor compiles a shader when it is first drawn, and until then
			// leaves a translucent surface out.
			if (I == 1)
			{
				FAssetCompilingManager::Get().FinishAllCompilation();
			}
		}
		return Target;
	}

	/** The mean luminance of the floor at `Point`, seen from straight above. */
	double FloorLight(UWorld& World, const FVector& Point)
	{
		UTextureRenderTarget2D* Target =
			Capture(World, Point + FVector(0, 0, 150), Point, 5, FIntPoint(16, 16), false);
		TArray<FFloat16Color> Pixels;
		Target->GameThread_GetRenderTargetResource()->ReadFloat16Pixels(Pixels);
		double Sum = 0;
		for (const FFloat16Color& Pixel : Pixels)
		{
			const FLinearColor Color = Pixel.GetFloats();
			Sum += 0.2126 * Color.R + 0.7152 * Color.G + 0.0722 * Color.B;
		}
		return Pixels.IsEmpty() ? 0 : Sum / Pixels.Num();
	}

	void Picture(UWorld& World, const FString& File, const FVector& At, const FVector& Toward)
	{
		UTextureRenderTarget2D* Target = Capture(World, At, Toward, 75, FIntPoint(1280, 720), true);
		FImage Image;
		if (FImageUtils::GetRenderTargetImage(Target, Image))
		{
			FImageUtils::SaveImageByExtension(*File, Image);
		}
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizGlassProbeTest, "ArchViz.GlassProbe", InteractionFlags)

bool FArchVizGlassProbeTest::RunTest(const FString&)
{
	FString Rooms;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizGlassRooms="), Rooms) || !FApp::CanEverRender())
	{
		AddInfo(TEXT("skipped: no rooms, or nothing renders (see ue_glass_probe)"));
		return true;
	}
	FString Shots;
	FParse::Value(FCommandLine::Get(), TEXT("ArchVizGlassShots="), Shots);

	FVector Point = FVector::ZeroVector;
	double Lit = 0, Closed = 0;
	{
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		FString Error;
		if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(Rooms / TEXT("window"), Error)))
		{
			return false;
		}
		UStaticMeshComponent* Window = nullptr;
		for (const ArchViz::FElement& Element : Viewer->Loaded().Scene.Elements)
		{
			if (Element.Kind == TEXT("window") && Element.Rotation >= 0)
			{
				Window = Cast<UStaticMeshComponent>(Viewer->Loaded().Elements.FindRef(Element.Id));
			}
		}
		const ADirectionalLight* Sun = Test.First<ADirectionalLight>();
		if (!TestNotNull(TEXT("the window"), Window) || !TestNotNull(TEXT("the sun"), Sun))
		{
			return false;
		}
		const FVector Ray = Sun->GetActorForwardVector();
		const FVector Centre = Window->Bounds.Origin;
		const FVector Extent = Window->Bounds.BoxExtent;
		const bool bAlongY = Extent.Y > Extent.X;
		// Out of the wall and into the room, the way the sun goes.
		const FVector In = bAlongY ? FVector(FMath::Sign(Ray.X), 0, 0) : FVector(0, FMath::Sign(Ray.Y), 0);
		const FVector Along = bAlongY ? FVector(0, 1, 0) : FVector(1, 0, 0);
		// Through the middle of one pane: the meeting rail is at the center.
		const FVector Pane = Centre + Along * (bAlongY ? Extent.Y : Extent.X) * 0.45;
		Point = Pane + Ray * (Pane.Z / -Ray.Z);
		Lit = FloorLight(*Test.World, Point);
		if (!Shots.IsEmpty())
		{
			Picture(*Test.World, Shots / TEXT("inside.png"), Centre + In * 220 + Along * 60 + FVector(0, 0, 30), Centre);
			Picture(*Test.World, Shots / TEXT("outside.png"), Centre - In * 260 + FVector(0, 0, 30), Centre);
			Picture(*Test.World, Shots / TEXT("glancing.png"), Centre - In * 70 - Along * 190 + FVector(0, 0, 20), Centre);
		}
	}
	{
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		FString Error;
		if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(Rooms / TEXT("wall"), Error)))
		{
			return false;
		}
		Closed = FloorLight(*Test.World, Point);
	}
	AddInfo(FString::Printf(TEXT("GlassProbe at (%s): behind the window %.5f, wall closed %.5f"),
		*Point.ToString(), Lit, Closed));
	UE_LOG(LogTemp, Display, TEXT("GlassProbe at (%s): behind the window %.5f, wall closed %.5f"), *Point.ToString(),
		Lit, Closed);
	TestTrue(TEXT("brighter behind the window than with the wall closed"), Lit > Closed * 1.5);
	return true;
}

#endif
