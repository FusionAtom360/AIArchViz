// SPDX-License-Identifier: MIT
// The world around the scene (T-405): the sky, the lighting settings, the
// start of a walk and walking itself (spec 12.3, 12.6; Q-123).

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/VolumetricCloudComponent.h"
#include "Engine/DirectionalLight.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/SkyLight.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "HAL/IConsoleManager.h"
#include "Misc/CommandLine.h"

using namespace ArchViz::Tests::Interaction;

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSkyTest, "ArchViz.Sky", InteractionFlags)

bool FArchVizSkyTest::RunTest(const FString&)
{
	// A package with no lights: the scene has no `lights` at all.
	const auto Count = [](const FPlayWorld& Test) {
		return FIntVector(Test.Count<ADirectionalLight>(), Test.Count<ASkyAtmosphere>(),
			Test.Count<ASkyLight>());
	};
	const auto Others = [](const FPlayWorld& Test) {
		return FIntPoint(Test.Count<AExponentialHeightFog>(), Test.Count<AVolumetricCloud>());
	};
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m2"), true, TEXT("null")))))
	{
		return false;
	}
	{
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		if (!Open(*this, *Viewer))
		{
			return false;
		}
		TestEqual(TEXT("sun, atmosphere, sky light"), Count(Test), FIntVector(1, 1, 1));
		TestEqual(TEXT("fog, clouds"), Others(Test), FIntPoint(1, 1));
		const ADirectionalLight* Sun = Test.First<ADirectionalLight>();
		TestTrue(TEXT("the sun lights the atmosphere"),
			Sun && Sun->GetLightComponent()->IsUsedAsAtmosphereSunLight());

		// The template's values (DEC-44), but the sun's strength, which is
		// daylight's (DEC-100).
		if (Sun)
		{
			const UDirectionalLightComponent* Light = CastChecked<UDirectionalLightComponent>(Sun->GetLightComponent());
			TestEqual(TEXT("sun intensity"), Light->Intensity, 120000.0f, 1e-3f);
			TestTrue(TEXT("sun uses temperature"), Light->bUseTemperature);
			TestEqual(TEXT("sun source angle"), Light->LightSourceAngle, 0.7357f, 1e-4f);
			TestEqual(TEXT("sun shadow distance"), Light->DynamicShadowDistanceMovableLight, 20000.0f, 1e-3f);
			TestEqual(TEXT("sun distance field shadows"), Light->DistanceFieldShadowDistance, 30000.0f, 1e-3f);
			TestTrue(TEXT("sun shadows clouds and atmosphere"),
				Light->bCastShadowsOnClouds && Light->bCastShadowsOnAtmosphere && Light->bEnableLightShaftOcclusion);
			const FRotator Rotation = Sun->GetActorRotation();
			TestEqual(TEXT("sun pitch"), Rotation.Pitch, -16.285559, 1e-3);
			TestEqual(TEXT("sun yaw"), Rotation.Yaw, 43.731944, 1e-3);
		}
		const AExponentialHeightFog* Fog = Test.First<AExponentialHeightFog>();
		TestTrue(TEXT("fog density"), Fog && FMath::IsNearlyEqual(Fog->GetComponent()->FogDensity, 0.0436f, 1e-5f));
		TestTrue(TEXT("fog place"), Fog && Fog->GetActorLocation().Equals(FVector(-5600, -50, -6850), 0.01));

		// A reload keeps the one sky and adds none.
		FString Error;
		TestTrue(TEXT("reloads"), Viewer->Reload(Error));
		TestEqual(TEXT("still one of each"), Count(Test), FIntVector(1, 1, 1));
		TestEqual(TEXT("still one fog and cloud"), Others(Test), FIntPoint(1, 1));

		// The scene document is not touched: no light of the package's own.
		TestEqual(TEXT("the package's lights stay its own"), Viewer->Loaded().Lights.Num(), 0);
	}
	{
		// The switch turns the sky off.
		const FString Before = FCommandLine::Get();
		FCommandLine::Append(TEXT(" -ArchVizNoSky"));
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		const bool bOpened = Open(*this, *Viewer);
		FCommandLine::Set(*Before);
		if (!bOpened)
		{
			return false;
		}
		TestEqual(TEXT("no sky actors"), Count(Test), FIntVector(0, 0, 0));
		TestEqual(TEXT("no fog or clouds"), Others(Test), FIntPoint(0, 0));
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLumenTest, "ArchViz.Lumen", InteractionFlags)

bool FArchVizLumenTest::RunTest(const FString&)
{
	// The template's lighting settings, from the host's DefaultEngine.ini (DEC-44).
	const auto Value = [](const TCHAR* Name) {
		const IConsoleVariable* Variable = IConsoleManager::Get().FindConsoleVariable(Name);
		return Variable ? Variable->GetInt() : -1;
	};
	TestEqual(TEXT("Lumen global illumination"), Value(TEXT("r.DynamicGlobalIlluminationMethod")), 1);
	TestEqual(TEXT("Lumen reflections"), Value(TEXT("r.ReflectionMethod")), 1);
	TestEqual(TEXT("mesh distance fields"), Value(TEXT("r.GenerateMeshDistanceFields")), 1);
	TestEqual(TEXT("virtual shadow maps"), Value(TEXT("r.Shadow.Virtual.Enable")), 1);
	// On by the owner's choice (DEC-466).
	TestEqual(TEXT("MegaLights"), Value(TEXT("r.MegaLights.EnableForProject")), 1);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizStartTest, "ArchViz.Start", InteractionFlags)

bool FArchVizStartTest::RunTest(const FString&)
{
	// No walk start and no bookmarks: the start is inside the first slab. The
	// slab is an L, 6 m by 6 m with the corner x > 2, y > 2 cut away, so the
	// middle of its bounding box (3, 3) is outside it. On the line y = 3 the
	// slab spans x = 0 to 2: the start is at x = 1 m, UE y = -3 m, standing on
	// the slab's top at 0.1 m.
	const FString Json =
		TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
		TEXT("\"fiducials\":[],\"elements\":[{\"id\":\"slab\",\"kind\":\"slab\",\"mesh\":null,")
		TEXT("\"translation\":[0,0,0],\"collision\":[{\"outline\":[")
		TEXT("[0,0],[6000000000,0],[6000000000,2000000000],[2000000000,2000000000],")
		TEXT("[2000000000,6000000000],[0,6000000000]],\"z_min\":-100000000,\"z_max\":100000000}]}]}");
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Json)) || !Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Pawn->GoToStart();
	const FVector Eye = Pawn->EyeLocation();
	TestEqual(TEXT("x"), Eye.X, 100.0, 0.5);
	TestEqual(TEXT("y"), Eye.Y, -300.0, 0.5);
	TestEqual(TEXT("eye height above the slab"), Eye.Z, 10.0 + 162.56, 0.5);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizWalkTest, "ArchViz.Walk", InteractionFlags)

bool FArchVizWalkTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	// A wall of collision from x = 2 m to 3 m, with no floor under the player.
	const FString Json =
		TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
		TEXT("\"fiducials\":[],\"elements\":[{\"id\":\"block\",\"kind\":\"wall\",\"mesh\":null,")
		TEXT("\"translation\":[2000000000,-1000000000,0],\"collision\":[{\"outline\":[")
		TEXT("[2000000000,-1000000000],[3000000000,-1000000000],[3000000000,1000000000],")
		TEXT("[2000000000,1000000000]],\"z_min\":0,\"z_max\":3000000000}]}]}");
	if (!TestTrue(TEXT("package"), WritePackage(Json)) || !Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Pawn->GoToStart();
	Pawn->GetCharacterMovement()->bRunPhysicsWithNoController = true;
	const double Height = Pawn->EyeLocation().Z;

	for (int32 Frame = 0; Frame < 240; ++Frame)
	{
		Pawn->AddMovementInput(FVector::ForwardVector);
		// A tick function runs once a frame.
		++GFrameCounter;
		Test.World->Tick(LEVELTICK_All, 1.0f / 60);
	}
	const FVector Eye = Pawn->EyeLocation();
	TestTrue(*FString::Printf(TEXT("walked to the wall, x = %f"), Eye.X), Eye.X > 150);
	TestTrue(*FString::Printf(TEXT("stopped by it, x = %f"), Eye.X), Eye.X < 200);
	TestEqual(TEXT("at the same height"), Eye.Z, Height, 0.1);
	return true;
}

#endif
