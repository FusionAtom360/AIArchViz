// SPDX-License-Identifier: MIT
// The full loader (T-404): an actor per element, the master material, the
// Proposed list, and the L-room against its document.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizSeal.h"
#include "ArchVizRuntime.h"
#include "ArchVizSceneLoader.h"
#include "ArchVizScenePackage.h"
#include "Components/LocalLightComponent.h"
#include "Components/PrimitiveComponent.h"
#include "Engine/Engine.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/Actor.h"
#include "HAL/FileManager.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/AutomationTest.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"

namespace ArchViz::Tests
{
	// Defined in ArchVizBridgeTests.cpp.
	TArray<uint8> TetrahedronGlb();
}

namespace
{
	constexpr EAutomationTestFlags LoaderFlags =
		EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter;

	/** A world that is destroyed with the test, with an actor to load under. */
	struct FLoadWorld
	{
		UWorld* World = nullptr;
		AActor* Owner = nullptr;

		FLoadWorld()
		{
			World = UWorld::CreateWorld(EWorldType::Game, false);
			FWorldContext& Context = GEngine->CreateNewWorldContext(EWorldType::Game);
			Context.SetCurrentWorld(World);
			Owner = World->SpawnActor<AActor>();
		}

		~FLoadWorld()
		{
			GEngine->DestroyWorldContext(World);
			World->DestroyWorld(false);
		}

		int32 Actors() const
		{
			int32 Count = 0;
			for (TActorIterator<AActor> It(World); It; ++It)
			{
				++Count;
			}
			return Count;
		}
	};

	/**
	 * A wall, and a Generated fixture that carries a light with an IES
	 * profile; two Proposed items, one of them with no default.
	 */
	const TCHAR* FullScene()
	{
		return TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
			TEXT("\"coordinate_system\":{\"handedness\":\"right\"},\"fiducials\":[],")
			TEXT("\"elements\":[")
			TEXT("{\"id\":\"wall\",\"kind\":\"wall\",\"label\":\"W-001\",\"mesh\":\"assets/e1.glb\",")
			TEXT("\"translation\":[1000000000,2000000000,0],")
			TEXT("\"material_slots\":{\"right\":\"m2\",\"left\":\"m1\"},")
			TEXT("\"collision\":[{\"outline\":[[1000000000,2000000000],[2000000000,2000000000],")
			TEXT("[2000000000,3000000000]],\"z_min\":0,\"z_max\":1000000000}]},")
			TEXT("{\"id\":\"fixture\",\"kind\":\"occurrence\",\"label\":\"EQ-002\",\"mesh\":\"assets/e1.glb\",")
			TEXT("\"translation\":[0,0,2000000000],\"occurrence\":{\"fidelity\":\"generated\"}}],")
			TEXT("\"lights\":[{\"id\":\"fixture\",\"kind\":\"spot\",\"lumens\":800,\"kelvin\":3500,")
			TEXT("\"position\":[0,0,2000000000],\"ies\":{\"asset\":\"a\",\"content_hash\":\"sha256:b\"}}],")
			TEXT("\"proposed_items\":[")
			TEXT("{\"collection\":\"occurrences\",\"entity\":\"fixture\",\"label\":\"EQ-002\",")
			TEXT("\"field\":\"/clearance/back\",\"reason\":\"proposed_default\",\"proposed_display\":\"0'-6\\\"\"},")
			TEXT("{\"collection\":\"roofs\",\"entity\":\"r\",\"label\":null,\"field\":\"/low_edge_height\",")
			TEXT("\"reason\":\"missing\",\"proposed_display\":null}]}");
	}

	bool WriteFullPackage(const FString& Dir)
	{
		IFileManager::Get().DeleteDirectory(*Dir, false, true);
		return FFileHelper::SaveStringToFile(FullScene(), *(Dir / TEXT("scene.json")),
				   FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) &&
			FFileHelper::SaveArrayToFile(ArchViz::Tests::TetrahedronGlb(), *(Dir / TEXT("assets/e1.glb"))) &&
			ArchViz::Tests::Seal(Dir);
	}

	bool LoadFull(FAutomationTestBase& Test, const FLoadWorld& World, ArchViz::FLoadResult& Out)
	{
		const FString Dir = FPaths::ProjectSavedDir() / TEXT("ArchVizFullTest");
		FString Error;
		const bool Loaded = WriteFullPackage(Dir) &&
			ArchViz::MakeBufferLoader()->Load(Dir, *World.Owner, Out, Error);
		return Test.TestTrue(*FString::Printf(TEXT("loads: %s"), *Error), Loaded);
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizElementActorsTest, "ArchViz.ElementActors", LoaderFlags)

bool FArchVizElementActorsTest::RunTest(const FString&)
{
	FLoadWorld Test;
	const int32 Before = Test.Actors();
	ArchViz::FLoadResult Loaded;
	if (!LoadFull(*this, Test, Loaded))
	{
		return false;
	}
	AActor* Wall = Loaded.Actors.FindRef(TEXT("wall"));
	AActor* Fixture = Loaded.Actors.FindRef(TEXT("fixture"));
	USceneComponent* WallMesh = Loaded.Elements.FindRef(TEXT("wall"));
	USceneComponent* FixtureMesh = Loaded.Elements.FindRef(TEXT("fixture"));
	UPrimitiveComponent* Solid = Loaded.Solids.FindRef(TEXT("wall"));
	ULightComponent* Light = Loaded.Lights.FindRef(TEXT("fixture"));
	if (!TestNotNull(TEXT("wall actor"), Wall) || !TestNotNull(TEXT("fixture actor"), Fixture) ||
		!TestNotNull(TEXT("wall mesh"), WallMesh) || !TestNotNull(TEXT("fixture mesh"), FixtureMesh) ||
		!TestNotNull(TEXT("wall collision"), Solid) || !TestNotNull(TEXT("light"), Light))
	{
		return false;
	}
	TestTrue(TEXT("two actors"), Wall != Fixture);
	TestTrue(TEXT("tagged with the id"), Wall->ActorHasTag(TEXT("wall")));
	TestTrue(TEXT("fixture tagged"), Fixture->ActorHasTag(TEXT("fixture")));
	TestTrue(TEXT("mesh is the wall's"), WallMesh->GetOwner() == Wall);
	TestTrue(TEXT("collision is the wall's"), Solid->GetOwner() == Wall);
	TestTrue(TEXT("light is the fixture's"), Light->GetOwner() == Fixture);
	TestEqual(TEXT("actor at the translation"), Wall->GetActorLocation(), FVector(100, -200, 0), 1e-4f);
	TestEqual(TEXT("mesh at the translation"), WallMesh->GetComponentLocation(), FVector(100, -200, 0), 1e-4f);
	TestEqual(TEXT("light at its position"), Light->GetComponentLocation(), FVector(0, 0, 200), 1e-4f);
	TestFalse(TEXT("the fixture casts no shadow"), CastChecked<UPrimitiveComponent>(FixtureMesh)->CastShadow != 0);
	TestTrue(TEXT("the wall does"), CastChecked<UPrimitiveComponent>(WallMesh)->CastShadow != 0);

	ArchViz::DestroyScene(*Test.Owner);
	TestEqual(TEXT("unloading leaves no actor"), Test.Actors(), Before - 1);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMasterMaterialTest, "ArchViz.MasterMaterial", LoaderFlags)

bool FArchVizMasterMaterialTest::RunTest(const FString&)
{
	FLoadWorld Test;
	ArchViz::FLoadResult Loaded;
	if (!LoadFull(*this, Test, Loaded))
	{
		return false;
	}
	// The wall takes the stand-in color of its first slot by name; the
	// fixture, with no slot, still gets the master material.
	for (const TCHAR* Id : { TEXT("wall"), TEXT("fixture") })
	{
		UPrimitiveComponent* Mesh = Cast<UPrimitiveComponent>(Loaded.Elements.FindRef(Id));
		UMaterialInstanceDynamic* Material = Mesh ? Cast<UMaterialInstanceDynamic>(Mesh->GetMaterial(0)) : nullptr;
		if (!TestNotNull(TEXT("material instance"), Material))
		{
			return false;
		}
		TestEqual(TEXT("parent"), Material->Parent->GetPathName(),
			FString(TEXT("/ArchVizBridge/M_ArchVizWorldAligned.M_ArchVizWorldAligned")));
		// A material the scene does not describe: the 12 in stand-in checker.
		float TileWidth = 0, TileHeight = 0, Checker = 0;
		TestTrue(TEXT("has TileWidth"), Material->GetScalarParameterValue(FName(TEXT("TileWidth")), TileWidth));
		TestTrue(TEXT("has TileHeight"), Material->GetScalarParameterValue(FName(TEXT("TileHeight")), TileHeight));
		TestTrue(TEXT("has Checker"), Material->GetScalarParameterValue(FName(TEXT("Checker")), Checker));
		TestEqual(TEXT("12 in wide in cm"), TileWidth, 30.48f, 1e-4f);
		TestEqual(TEXT("12 in tall in cm"), TileHeight, 30.48f, 1e-4f);
		TestEqual(TEXT("a checker"), Checker, 1.0f);
	}
	UMaterialInstanceDynamic* Material =
		Cast<UMaterialInstanceDynamic>(Cast<UPrimitiveComponent>(Loaded.Elements[TEXT("wall")])->GetMaterial(0));
	FLinearColor Color = FLinearColor::Black;
	TestTrue(TEXT("has Color"), Material->GetVectorParameterValue(FName(TEXT("Color")), Color));
	TestTrue(TEXT("color of the left slot"), Color.Equals(ArchViz::StandInColor(TEXT("m1"))));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizProposedListTest, "ArchViz.ProposedList", LoaderFlags)

bool FArchVizProposedListTest::RunTest(const FString&)
{
	FLoadWorld Test;
	ArchViz::FLoadResult Loaded;
	if (!LoadFull(*this, Test, Loaded) || !TestEqual(TEXT("lines"), Loaded.Proposed.Num(), 4))
	{
		return false;
	}
	TestEqual(TEXT("a default"), Loaded.Proposed[0], FString(TEXT("EQ-002 clearance back: 0'-6\"")));
	TestEqual(TEXT("no default"), Loaded.Proposed[1], FString(TEXT("roofs low edge height: not set")));
	TestEqual(TEXT("generated"), Loaded.Proposed[2], FString(TEXT("EQ-002 model: Generated")));
	TestEqual(TEXT("IES"), Loaded.Proposed[3], FString(TEXT("EQ-002 IES profile: not applied")));
	return true;
}

/**
 * T-404 Done when: the L-room loads with its fiducials and known dimensions
 * within 1 mm of the document. `-ArchVizLRoom=` names its Scene Package; the
 * ignored xtask test `ue_automation` writes one and passes it.
 */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLRoomTest, "ArchViz.LRoom", LoaderFlags)

bool FArchVizLRoomTest::RunTest(const FString&)
{
	FString Package;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizLRoom="), Package))
	{
		AddError(TEXT("no -ArchVizLRoom= package; run `cargo test -p archviz-xtask -- --ignored ue_automation`"));
		return false;
	}
	FLoadWorld Test;
	ArchViz::FLoadResult Loaded;
	FString Error;
	if (!TestTrue(TEXT("loads"), ArchViz::MakeBufferLoader()->Load(Package, *Test.Owner, Loaded, Error)))
	{
		AddError(Error);
		return false;
	}
	// 1 mm.
	constexpr double Tolerance = 0.1;
	constexpr double Inch = 2.54;

	// The fixture script's datums, in inches (x, y); UE = (x, -y, z).
	struct FDatum
	{
		const TCHAR* Name;
		double X, Y;
	};
	const FDatum Datums[] = { { TEXT("F-A"), 0, 0 }, { TEXT("F-B"), 240, 0 }, { TEXT("F-C"), 240, 96 },
		{ TEXT("F-D"), 0, 180 } };
	for (const FDatum& Datum : Datums)
	{
		const USceneComponent* At = Loaded.Fiducials.FindRef(Datum.Name);
		if (TestNotNull(Datum.Name, At))
		{
			const FVector Expected(Datum.X * Inch, -Datum.Y * Inch, 0);
			TestTrue(*FString::Printf(TEXT("%s at %s"), Datum.Name, *At->GetComponentLocation().ToString()),
				At->GetComponentLocation().Equals(Expected, Tolerance));
		}
	}

	// Walls 6 in thick on a 20 ft line leave 19'-6" between their faces, and
	// the ceiling is 9'-0" above the floor. Measured by traces against the
	// scene, from a point clear of the openings and the equipment.
	Test.World->bShouldSimulatePhysics = true;
	Test.World->Tick(LEVELTICK_All, 0.016f);
	const FVector From = FVector(60, -60, 100) * Inch;
	const auto Reach = [&](const FVector& Direction, FVector& Out) {
		FHitResult Hit;
		const bool bHit = Test.World->LineTraceSingleByChannel(Hit, From, From + Direction * 2000, ECC_Visibility);
		Out = Hit.ImpactPoint;
		return bHit;
	};
	FVector West, East, Down, Up;
	if (TestTrue(TEXT("west wall"), Reach(FVector(-1, 0, 0), West)) &&
		TestTrue(TEXT("east wall"), Reach(FVector(1, 0, 0), East)))
	{
		TestEqual(TEXT("19'-6\" wall to wall"), East.X - West.X, 234 * Inch, Tolerance);
	}
	if (TestTrue(TEXT("floor"), Reach(FVector(0, 0, -1), Down)) && TestTrue(TEXT("ceiling"), Reach(FVector(0, 0, 1), Up)))
	{
		TestEqual(TEXT("9'-0\" floor to ceiling"), Up.Z - Down.Z, 108 * Inch, Tolerance);
	}

	// The drawn meshes agree: the floor slab is 246 by 186 by 4 in.
	const FString* Slab = nullptr;
	for (const TPair<FString, AActor*>& Pair : Loaded.Actors)
	{
		const USceneComponent* Mesh = Loaded.Elements.FindRef(Pair.Key);
		if (Mesh && FMath::IsNearlyEqual(Mesh->Bounds.GetBox().Max.Z, 0.0, Tolerance) &&
			FMath::IsNearlyEqual(Mesh->Bounds.GetBox().GetSize().Z, 4 * Inch, Tolerance))
		{
			Slab = &Pair.Key;
		}
	}
	if (TestNotNull(TEXT("slab"), Slab))
	{
		const FVector Size = Loaded.Elements[*Slab]->Bounds.GetBox().GetSize();
		TestEqual(TEXT("slab east"), Size.X, 246 * Inch, Tolerance);
		TestEqual(TEXT("slab north"), Size.Y, 186 * Inch, Tolerance);
	}
	TestEqual(TEXT("an actor per element"), Loaded.Actors.Num(), 12);
	TestEqual(TEXT("Proposed items"), Loaded.Proposed.Num(), 5);
	return true;
}

#endif
