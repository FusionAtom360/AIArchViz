// SPDX-License-Identifier: MIT
// Interaction (T-405): look-at, variant cycling, selections.json, reload,
// bookmarks and walking (spec 12.3, 12.6; Q-123).

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizPawn.h"
#include "ArchVizRuntime.h"
#include "ArchVizViewer.h"
#include "Components/InputComponent.h"
#include "Components/PrimitiveComponent.h"
#include "Components/DirectionalLightComponent.h"
#include "Engine/DirectionalLight.h"
#include "Engine/Engine.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/SkyLight.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/VolumetricCloudComponent.h"
#include "Engine/World.h"
#include "HAL/IConsoleManager.h"
#include "Misc/CommandLine.h"
#include "EngineUtils.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "GameFramework/WorldSettings.h"
#include "HAL/FileManager.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "UnrealClient.h"

namespace ArchViz::Tests
{
	// Defined in ArchVizBridgeTests.cpp.
	TArray<uint8> TetrahedronGlb();
}

namespace
{
	constexpr EAutomationTestFlags InteractionFlags =
		EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter;

	/** A playing world that is destroyed with the test. */
	struct FPlayWorld
	{
		UWorld* World = nullptr;

		FPlayWorld()
		{
			World = UWorld::CreateWorld(EWorldType::Game, false);
			FWorldContext& Context = GEngine->CreateNewWorldContext(EWorldType::Game);
			Context.SetCurrentWorld(World);
			World->InitializeActorsForPlay(FURL());
			World->BeginPlay();
			// Without a game mode, nothing begins play, and nothing would tick.
			World->GetWorldSettings()->NotifyBeginPlay();
		}

		~FPlayWorld()
		{
			GEngine->DestroyWorldContext(World);
			World->DestroyWorld(false);
		}

		AArchVizViewer* Viewer() const
		{
			return World->SpawnActor<AArchVizViewer>();
		}

		AArchVizPawn* Pawn(AArchVizViewer* Viewer) const
		{
			FActorSpawnParameters Params;
			Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
			AArchVizPawn* Out = World->SpawnActor<AArchVizPawn>(FVector::ZeroVector, FRotator::ZeroRotator, Params);
			Out->SetViewer(Viewer);
			return Out;
		}

		template <typename T>
		int32 Count() const
		{
			int32 Out = 0;
			for (TActorIterator<T> It(World); It; ++It)
			{
				++Out;
			}
			return Out;
		}

		template <typename T>
		T* First() const
		{
			TActorIterator<T> It(World);
			return It ? *It : nullptr;
		}

		int32 Tagged(const TCHAR* Id) const
		{
			int32 Count = 0;
			for (TActorIterator<AActor> It(World); It; ++It)
			{
				Count += It->ActorHasTag(Id) ? 1 : 0;
			}
			return Count;
		}
	};

	/** An element drawn as the tetrahedron, `X` meters east of the origin. */
	FString Element(const TCHAR* Id, int32 X, const TCHAR* Extra)
	{
		return FString::Printf(
			TEXT("{\"id\":\"%s\",\"mesh\":\"assets/e1.glb\",\"translation\":[%lld,0,0],%s}"),
			Id, static_cast<long long>(X) * 1000000000, Extra);
	}

	FString Slot(const TCHAR* Id, const TCHAR* Owner, const TCHAR* Kind, const TCHAR* Options,
		const TCHAR* Selected)
	{
		return FString::Printf(
			TEXT("{\"id\":\"%s\",\"owner\":\"%s\",\"kind\":\"%s\",\"options\":[%s],\"selected\":\"%s\"}"),
			Id, Owner, Kind, Options, Selected);
	}

	/**
	 * A wall with a material and a lighting slot, a door with a model slot, two
	 * occurrences of a type with a material slot, and a slot on a space, which
	 * nothing reaches. Two bookmarks, listed out of name order.
	 */
	FString Scene(int32 WallX, const TCHAR* WallSelected, bool bWithDoor, const TCHAR* WalkStart)
	{
		TArray<FString> Elements = {
			Element(TEXT("wall"), WallX,
				TEXT("\"kind\":\"wall\",\"label\":\"W-001\",\"material_slots\":{\"left\":\"m0\"}")),
			Element(TEXT("eq1"), 20,
				TEXT("\"kind\":\"occurrence\",\"label\":\"EQ-001\",\"occurrence\":{\"element_type\":\"type\"}")),
			Element(TEXT("eq2"), 30,
				TEXT("\"kind\":\"occurrence\",\"label\":\"EQ-002\",\"occurrence\":{\"element_type\":\"type\"}")),
		};
		if (bWithDoor)
		{
			Elements.Add(Element(TEXT("door"), 10, TEXT("\"kind\":\"door\"")));
		}
		const TArray<FString> Slots = {
			Slot(TEXT("s1"), TEXT("wall"), TEXT("material"), TEXT("\"m1\",\"m2\""), WallSelected),
			Slot(TEXT("s2"), TEXT("wall"), TEXT("lighting"), TEXT("\"l1\",\"l2\",\"l3\""), TEXT("l1")),
			Slot(TEXT("s3"), TEXT("type"), TEXT("material"), TEXT("\"m3\",\"m4\""), TEXT("m3")),
			Slot(TEXT("s4"), TEXT("door"), TEXT("model"), TEXT("\"v1\",\"v2\""), TEXT("v2")),
			Slot(TEXT("s5"), TEXT("space"), TEXT("material"), TEXT("\"m5\",\"m6\""), TEXT("m5")),
		};
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
			TEXT("\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"Test\"},")
			TEXT("\"storeys\":[{\"id\":\"ground\",\"elevation\":1000000000}],")
			TEXT("\"fiducials\":[],\"elements\":[%s],\"variant_slots\":[%s],")
			TEXT("\"camera_bookmarks\":[")
			TEXT("{\"id\":\"b1\",\"name\":\"Zed\",\"storey\":\"ground\",\"x\":5000000000,\"y\":6000000000,")
			TEXT("\"z\":2600000000,\"heading_millidegrees\":0},")
			TEXT("{\"id\":\"b2\",\"name\":\"Entry\",\"storey\":\"ground\",\"x\":1000000000,\"y\":2000000000,")
			TEXT("\"z\":2700000000,\"heading_millidegrees\":90000}],")
			TEXT("\"default_walk_start\":%s}"),
			*FString::Join(Elements, TEXT(",")), *FString::Join(Slots, TEXT(",")), WalkStart);
	}

	FString PackageDir()
	{
		return FPaths::ProjectSavedDir() / TEXT("ArchVizInteractionTest");
	}

	bool WriteScene(const FString& Json)
	{
		return FFileHelper::SaveStringToFile(Json, *(PackageDir() / TEXT("scene.json")),
			FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	}

	bool WritePackage(const FString& Json)
	{
		IFileManager::Get().DeleteDirectory(*PackageDir(), false, true);
		return WriteScene(Json) &&
			FFileHelper::SaveArrayToFile(ArchViz::Tests::TetrahedronGlb(), *(PackageDir() / TEXT("assets/e1.glb")));
	}

	FString Selections()
	{
		FString Out;
		FFileHelper::LoadFileToString(Out, *(PackageDir() / TEXT("selections.json")));
		return Out;
	}

	/** selections.json with the selected option of s1 to s5. */
	FString Expected(const TCHAR* S1, const TCHAR* S2, const TCHAR* S3, const TCHAR* S4, const TCHAR* S5)
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"project\":\"p\",\"selections\":[")
			TEXT("{\"slot\":\"s1\",\"selected\":\"%s\"},{\"slot\":\"s2\",\"selected\":\"%s\"},")
			TEXT("{\"slot\":\"s3\",\"selected\":\"%s\"},{\"slot\":\"s4\",\"selected\":\"%s\"},")
			TEXT("{\"slot\":\"s5\",\"selected\":\"%s\"}]}"),
			S1, S2, S3, S4, S5);
	}

	bool Open(FAutomationTestBase& Test, AArchVizViewer& Viewer)
	{
		FString Error;
		const bool Opened = Viewer.Open(PackageDir(), Error);
		return Test.TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Opened);
	}

	/** Whether an element's mesh is drawn in the material id's color. */
	bool Colored(const AArchVizViewer& Viewer, const TCHAR* Id, const TCHAR* Material)
	{
		UPrimitiveComponent* Mesh = Cast<UPrimitiveComponent>(Viewer.Loaded().Elements.FindRef(Id));
		UMaterialInstanceDynamic* Instance =
			Mesh ? Cast<UMaterialInstanceDynamic>(Mesh->GetMaterial(0)) : nullptr;
		FLinearColor Color;
		return Instance && Instance->GetVectorParameterValue(FName(TEXT("Color")), Color) &&
			Color.Equals(ArchViz::StandInColor(Material), 1e-3f);
	}

	/** Faces the pawn at the element `X` meters east: its face at UE y = 0. */
	void Face(AArchVizPawn& Pawn, int32 X)
	{
		Pawn.Stand(FVector(X * 100.0 + 20, 300, 100), 0, -90);
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizCycleSlotsTest, "ArchViz.CycleSlots", InteractionFlags)

bool FArchVizCycleSlotsTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m2"), true, TEXT("null")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	TestTrue(TEXT("the selected material shows from load"), Colored(*Viewer, TEXT("wall"), TEXT("m2")));
	TestTrue(TEXT("a type's slot colors one"), Colored(*Viewer, TEXT("eq1"), TEXT("m3")));
	TestTrue(TEXT("and the other"), Colored(*Viewer, TEXT("eq2"), TEXT("m3")));
	TestEqual(TEXT("nothing written by a load"), Selections(), FString());

	TestEqual(TEXT("wall"), Viewer->SlotsOf(TEXT("wall")), TArray<FString>({ TEXT("s1"), TEXT("s2") }));
	TestEqual(TEXT("occurrence"), Viewer->SlotsOf(TEXT("eq2")), TArray<FString>({ TEXT("s3") }));
	TestEqual(TEXT("door"), Viewer->SlotsOf(TEXT("door")), TArray<FString>({ TEXT("s4") }));

	// A material slot, wrapping to the first option.
	FString Status;
	TestTrue(TEXT("material cycles"), Viewer->Cycle(TEXT("s1"), Status));
	TestTrue(TEXT("recolored"), Colored(*Viewer, TEXT("wall"), TEXT("m1")));
	TestEqual(TEXT("after material"), Selections(),
		Expected(TEXT("m1"), TEXT("l1"), TEXT("m3"), TEXT("v2"), TEXT("m5")));

	TestTrue(TEXT("lighting cycles"), Viewer->Cycle(TEXT("s2"), Status));
	TestEqual(TEXT("after lighting"), Selections(),
		Expected(TEXT("m1"), TEXT("l2"), TEXT("m3"), TEXT("v2"), TEXT("m5")));
	TestEqual(TEXT("says which"), Viewer->Describe(TEXT("s2"), TEXT("wall")),
		FString(TEXT("W-001 lighting option 2 of 3")));
	TestTrue(TEXT("lighting leaves the color"), Colored(*Viewer, TEXT("wall"), TEXT("m1")));

	TestTrue(TEXT("a type's slot cycles"), Viewer->Cycle(TEXT("s3"), Status));
	TestTrue(TEXT("one recolored"), Colored(*Viewer, TEXT("eq1"), TEXT("m4")));
	TestTrue(TEXT("both recolored"), Colored(*Viewer, TEXT("eq2"), TEXT("m4")));

	TestTrue(TEXT("model cycles"), Viewer->Cycle(TEXT("s4"), Status));
	TestEqual(TEXT("after all"), Selections(),
		Expected(TEXT("m1"), TEXT("l2"), TEXT("m4"), TEXT("v1"), TEXT("m5")));

	TestFalse(TEXT("no such slot"), Viewer->Cycle(TEXT("nope"), Status));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLookAtTest, "ArchViz.LookAt", InteractionFlags)

bool FArchVizLookAtTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	// A door has no collision, and is looked at all the same.
	TestEqual(TEXT("door"), Viewer->ElementAt(FVector(1020, 300, 100), FVector(1020, -300, 100)),
		FString(TEXT("door")));
	TestEqual(TEXT("nearest of two"), Viewer->ElementAt(FVector(4000, -10, 10), FVector(-100, -10, 10)),
		FString(TEXT("eq2")));
	TestEqual(TEXT("nothing"), Viewer->ElementAt(FVector(1020, 300, 100), FVector(1020, 900, 100)), FString());

	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Face(*Pawn, 0);
	Pawn->Interact();
	TestEqual(TEXT("E cycles the first slot"), Pawn->GetStatus(),
		FString(TEXT("W-001 material option 2 of 2 (slot 1 of 2)")));
	Pawn->NextSlot();
	TestEqual(TEXT("Q picks the next"), Pawn->GetStatus(),
		FString(TEXT("W-001 lighting option 1 of 3 (slot 2 of 2)")));
	Pawn->Interact();
	TestEqual(TEXT("and E cycles it"), Selections(),
		Expected(TEXT("m2"), TEXT("l2"), TEXT("m3"), TEXT("v2"), TEXT("m5")));

	Face(*Pawn, 30);
	Pawn->Interact();
	TestEqual(TEXT("another element"), Pawn->GetStatus(), FString(TEXT("EQ-002 material option 2 of 2")));

	// Looking away from everything.
	Pawn->Stand(FVector(20, 300, 100), 0, 90);
	const FString Before = Selections();
	Pawn->Interact();
	TestEqual(TEXT("nothing to cycle"), Selections(), Before);
	TestEqual(TEXT("and nothing said"), Pawn->GetStatus(), FString());

	UInputComponent* Input = NewObject<UInputComponent>(Pawn);
	Pawn->SetupPlayerInputComponent(Input);
	for (const FKey& Key : { EKeys::E, EKeys::Q, EKeys::R, EKeys::P, EKeys::One, EKeys::Nine })
	{
		TestTrue(*FString::Printf(TEXT("%s is bound"), *Key.ToString()),
			Input->KeyBindings.ContainsByPredicate(
				[&](const FInputKeyBinding& Binding) { return Binding.Chord.Key == Key; }));
	}

	FScreenshotRequest::Reset();
	Pawn->TakeScreenshot();
	TestTrue(TEXT("screenshot asked for"), FScreenshotRequest::IsScreenshotRequested());
	FScreenshotRequest::Reset();
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadTest, "ArchViz.Reload", InteractionFlags)

bool FArchVizReloadTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	FString Status;
	Viewer->Cycle(TEXT("s2"), Status);

	// The package changes on disk: the wall moves, the door goes.
	if (!TestTrue(TEXT("rewritten"), WriteScene(Scene(40, TEXT("m2"), false, TEXT("null")))))
	{
		return false;
	}
	Pawn->ReloadScene();
	AActor* Wall = Viewer->Loaded().Actors.FindRef(TEXT("wall"));
	if (!TestNotNull(TEXT("wall after reload"), Wall))
	{
		return false;
	}
	TestEqual(TEXT("moved"), Wall->GetActorLocation(), FVector(4000, 0, 0), 1e-4f);
	TestEqual(TEXT("one wall"), Test.Tagged(TEXT("wall")), 1);
	TestEqual(TEXT("no door"), Test.Tagged(TEXT("door")), 0);
	TestTrue(TEXT("the document's selection shows"), Colored(*Viewer, TEXT("wall"), TEXT("m2")));
	Viewer->Cycle(TEXT("s1"), Status);
	TestEqual(TEXT("the file starts again from the document"), Selections(),
		Expected(TEXT("m1"), TEXT("l1"), TEXT("m3"), TEXT("v2"), TEXT("m5")));

	// A package that cannot be read leaves the scene alone.
	if (!TestTrue(TEXT("broken"), WriteScene(TEXT("{"))))
	{
		return false;
	}
	Pawn->ReloadScene();
	TestTrue(TEXT("says why"), Pawn->GetStatus().Contains(TEXT("scene.json")));
	TestEqual(TEXT("the wall stays"), Test.Tagged(TEXT("wall")), 1);
	TestTrue(TEXT("still cycles"), Viewer->Cycle(TEXT("s1"), Status));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizBookmarksTest, "ArchViz.Bookmarks", InteractionFlags)

bool FArchVizBookmarksTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("\"b1\"")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Pawn->GoToStart();
	TestEqual(TEXT("walk start"), Pawn->EyeLocation(), FVector(500, -600, 260), 1e-2f);

	// "Entry" is first by name; heading 90 degrees is north, UE -y.
	TestTrue(TEXT("first"), Pawn->GoToBookmark(1));
	TestEqual(TEXT("eye"), Pawn->EyeLocation(), FVector(100, -200, 270), 1e-2f);
	TestEqual(TEXT("facing north"), Pawn->GetActorForwardVector(), FVector(0, -1, 0), 1e-4f);
	TestTrue(TEXT("second"), Pawn->GoToBookmark(2));
	TestFalse(TEXT("no third"), Pawn->GoToBookmark(3));

	// Without a walk start: the origin, at the catalog eye height of 5'-4".
	if (!TestTrue(TEXT("rewritten"), WriteScene(Scene(0, TEXT("m1"), true, TEXT("null")))))
	{
		return false;
	}
	Pawn->ReloadScene();
	Pawn->GoToStart();
	TestEqual(TEXT("origin"), Pawn->EyeLocation(), FVector(0, 0, 162.56), 1e-2f);
	return true;
}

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

		// The template's values (DEC-44).
		if (Sun)
		{
			const UDirectionalLightComponent* Light = CastChecked<UDirectionalLightComponent>(Sun->GetLightComponent());
			TestEqual(TEXT("sun intensity"), Light->Intensity, 6.0f, 1e-3f);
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
