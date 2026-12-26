// SPDX-License-Identifier: MIT
// Doors that open with E (T-626): each kind closed and open, its collision,
// and a player in its way. A textured door's texture moves with it (T-627).

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizDoor.h"
#include "ArchVizInteractionHelpers.h"
#include "ArchVizModel.h"
#include "ArchVizQuadGlb.h"
#include "Components/BoxComponent.h"
#include "Components/CapsuleComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/Texture.h"
#include "ImageUtils.h"
#include "Serialization/JsonSerializer.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	/** One leaf, its box in the package's nanometers in the door's frame. */
	FString Leaf(int64 X0, int64 Y0, int64 Z0, int64 X1, int64 Y1, int64 Z1)
	{
		return FString::Printf(
			TEXT("{\"mesh\":\"assets/leaf.glb\",\"min\":[%lld,%lld,%lld],\"max\":[%lld,%lld,%lld]}"),
			X0, Y0, Z0, X1, Y1, Z1);
	}

	// A 36 by 80 in doorway about the origin in a 4 1/2 in wall along x, and a
	// 9 by 7 ft one for the garage door.
	FString SwingDoor()
	{
		return TEXT("{\"motion\":{\"kind\":\"swing\",\"pivot\":[-440000000,58000000],\"degrees\":90},\"leaves\":[") +
			Leaf(-437000000, 22000000, 13000000, 437000000, 57000000, 2009000000) + TEXT("]}");
	}

	FString SlideDoor()
	{
		return TEXT("{\"motion\":{\"kind\":\"slide\",\"by\":965200000},\"leaves\":[") +
			Leaf(-508000000, 70000000, 13000000, 508000000, 114000000, 2100000000) + TEXT("]}");
	}

	/** The garage door, its track starting to bend at `Top` with `Radius`. */
	FString OverheadDoor(int64 Top = 2133600000, int64 Radius = 304800000)
	{
		TArray<FString> Panels;
		for (int64 I = 0; I < 4; ++I)
		{
			Panels.Add(Leaf(-1320000000, -10000000, 25000000 + I * 527000000, 1320000000, 34000000,
				525000000 + I * 527000000));
		}
		return FString::Printf(TEXT("{\"motion\":{\"kind\":\"overhead\",\"toward\":\"left\",\"top\":%lld,")
			TEXT("\"radius\":%lld},\"leaves\":["), Top, Radius) +
			FString::Join(Panels, TEXT(",")) + TEXT("]}");
	}

	/**
	 * A package of one door `rotation` quarter turns round, its leaves a flat
	 * quad in the slot "leaf". With `Material`, a row of the scene's
	 * materials with the id "m", the leaf takes it, textured by t.png.
	 */
	bool WriteDoor(const FString& Door, int32 Rotation = 0, const FString& Material = FString())
	{
		TArray<FColor> Colors;
		Colors.Init(FColor(160, 110, 70), 16);
		TArray64<uint8> Png;
		FImageUtils::PNGCompressImageArray(4, 4, Colors, Png);
		if (!WritePackage(FString()) ||
			!FFileHelper::SaveArrayToFile(ArchViz::Tests::QuadGlb(1, 2, nullptr, TEXT("leaf")),
				*(PackageDir() / TEXT("assets/leaf.glb"))) ||
			!FFileHelper::SaveArrayToFile(Png, *(PackageDir() / TEXT("assets/textures/t.png"))))
		{
			return false;
		}
		return WriteScene(FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
			TEXT("\"coordinate_system\":{\"handedness\":\"right\"},\"project\":{\"id\":\"p\",\"name\":\"Doors\"},")
			TEXT("\"storeys\":[{\"id\":\"ground\",\"elevation\":0}],\"fiducials\":[],\"elements\":[")
			TEXT("{\"id\":\"door\",\"kind\":\"door\",\"translation\":[0,0,0],\"rotation\":%d,\"door\":%s%s}],")
			TEXT("\"materials\":[%s],")
			TEXT("\"variant_slots\":[],\"camera_bookmarks\":[],\"default_walk_start\":null}"),
			Rotation, *Door, Material.IsEmpty() ? TEXT("") : TEXT(",\"material_slots\":{\"leaf\":\"m\"}"),
			*Material));
	}

	/** Whether a player could not walk from `From` to `To` for a wall or a door. */
	bool Blocked(const FPlayWorld& Test, const FVector& From, const FVector& To)
	{
		return Test.World->SweepTestByObjectType(From, To, FQuat::Identity,
			FCollisionObjectQueryParams(ECC_WorldStatic), FCollisionShape::MakeCapsule(20, 80));
	}

	/** Through the middle of the doorway, and near its two jambs. */
	bool AllBlocked(const FPlayWorld& Test, double Jamb)
	{
		bool bAll = true;
		for (const double X : { -Jamb, 0.0, Jamb })
		{
			bAll &= Blocked(Test, FVector(X, 150, 100), FVector(X, -150, 100));
		}
		return bAll;
	}

	bool AnyBlocked(const FPlayWorld& Test, double Jamb)
	{
		bool bAny = false;
		for (const double X : { -Jamb, 0.0, Jamb })
		{
			bAny |= Blocked(Test, FVector(X, 150, 100), FVector(X, -150, 100));
		}
		return bAny;
	}

	/** The world box of leaf `At` of the door. */
	FBox LeafBox(const AArchVizViewer& Viewer, int32 At = 0)
	{
		const ArchViz::FPlacedDoor* Door = Viewer.Loaded().Doors.Find(TEXT("door"));
		return Door && Door->Boxes.IsValidIndex(At) ? Door->Boxes[At]->Bounds.GetBox() : FBox(ForceInit);
	}

	/**
	 * Loads the door, sees it closed and in the way, opens it with E's slot,
	 * sees the way clear `Jamb` cm either side, and closes it again.
	 */
	bool OpenAndClose(FAutomationTestBase& Test, const FPlayWorld& Play, AArchVizViewer& Viewer, double Jamb,
		TFunctionRef<void(const FBox& Closed)> AtOpen)
	{
		if (!Open(Test, Viewer))
		{
			return false;
		}
		const TArray<FString> Slots = Viewer.SlotsOf(TEXT("door"));
		if (!Test.TestEqual(TEXT("one slot"), Slots.Num(), 1))
		{
			return false;
		}
		const FBox Closed = LeafBox(Viewer);
		Test.TestEqual(TEXT("closed"), Viewer.Prompt(Slots[0]).Value, FString(TEXT("closed")));
		Test.TestTrue(TEXT("a closed door blocks"), AllBlocked(Play, Jamb));

		FString Status;
		Test.TestTrue(TEXT("E"), Viewer.Cycle(Slots[0], Status));
		Test.TestEqual(TEXT("open"), Viewer.Prompt(Slots[0]).Value, FString(TEXT("open")));
		Viewer.MoveDoors(ArchViz::DoorSeconds / 2);
		Test.TestFalse(TEXT("half way it has moved"), LeafBox(Viewer).Equals(Closed, 1));
		Viewer.MoveDoors(ArchViz::DoorSeconds);
		Test.TestFalse(TEXT("an open door lets through"), AnyBlocked(Play, Jamb));
		AtOpen(Closed);

		Test.TestTrue(TEXT("E again"), Viewer.Cycle(Slots[0], Status));
		Viewer.MoveDoors(2 * ArchViz::DoorSeconds);
		Test.TestTrue(TEXT("back where it was"), LeafBox(Viewer).Equals(Closed, 0.1));
		Test.TestTrue(TEXT("and blocks again"), AllBlocked(Play, Jamb));
		Test.TestEqual(TEXT("nothing is written"), Selections(), FString());
		return true;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSwingDoorTest, "ArchViz.Doors.Swing", InteractionFlags)

bool FArchVizSwingDoorTest::RunTest(const FString&)
{
	FPlayWorld Play;
	AArchVizViewer* Viewer = Play.Viewer();
	if (!TestTrue(TEXT("package"), WriteDoor(SwingDoor())))
	{
		return false;
	}
	return OpenAndClose(*this, Play, *Viewer, 20, [&](const FBox& Closed) {
		// A quarter turn: along x before, along y after, on the hinge jamb
		// and out from the left face, which is UE's -y.
		const FBox Now = LeafBox(*Viewer);
		TestEqual(TEXT("as deep as it was wide"), Now.GetSize().Y, Closed.GetSize().X, 0.1);
		TestTrue(TEXT("by the hinge"), Now.GetCenter().X < -38);
		TestTrue(TEXT("toward the left face"), Now.Min.Y < -80 && Now.Max.Y < 0);
	});
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSlideDoorTest, "ArchViz.Doors.Slide", InteractionFlags)

bool FArchVizSlideDoorTest::RunTest(const FString&)
{
	FPlayWorld Play;
	AArchVizViewer* Viewer = Play.Viewer();
	if (!TestTrue(TEXT("package"), WriteDoor(SlideDoor())))
	{
		return false;
	}
	return OpenAndClose(*this, Play, *Viewer, 20, [&](const FBox& Closed) {
		TestEqual(TEXT("slid along x"), LeafBox(*Viewer).GetCenter(), Closed.GetCenter() + FVector(96.52, 0, 0), 0.01f);
	});
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizOverheadDoorTest, "ArchViz.Doors.Overhead", InteractionFlags)

bool FArchVizOverheadDoorTest::RunTest(const FString&)
{
	FPlayWorld Play;
	AArchVizViewer* Viewer = Play.Viewer();
	if (!TestTrue(TEXT("package"), WriteDoor(OverheadDoor())) || !Open(*this, *Viewer))
	{
		return false;
	}
	// Closed, every panel stands upright, the top one too.
	for (int32 I = 0; I < 4; ++I)
	{
		TestTrue(TEXT("upright while closed"), LeafBox(*Viewer, I).GetSize().Y < 6);
	}
	return OpenAndClose(*this, Play, *Viewer, 100, [&](const FBox&) {
		for (int32 I = 0; I < 4; ++I)
		{
			const FBox Panel = LeafBox(*Viewer, I);
			TestEqual(TEXT("level 12 in over the head"), Panel.GetCenter().Z, 243.84, 0.1);
			TestTrue(TEXT("lying flat"), Panel.GetSize().Z < 6);
			// The left face is UE's -y.
			TestTrue(TEXT("back from the wall"), Panel.Max.Y < -25);
		}
	});
}

/**
 * No panel goes above the level track at any point of the way, and each ends
 * on it: under a ceiling with room over the door, and under one below its
 * head (T-628).
 */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizOverheadCeilingTest, "ArchViz.Doors.OverheadCeiling", InteractionFlags)

bool FArchVizOverheadCeilingTest::RunTest(const FString&)
{
	// The door's head is at 213.3 cm. The level track: 12 in above it, then 8 in
	// below it.
	const int64 Tracks[][2] = { { 2133600000, 304800000 }, { 1778000000, 152400000 } };
	for (const int64(&Track)[2] : Tracks)
	{
		TSharedPtr<FJsonObject> Json;
		const TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(OverheadDoor(Track[0], Track[1]));
		ArchViz::FDoor Door;
		if (!TestTrue(TEXT("parsed"), FJsonSerializer::Deserialize(Reader, Json) && ArchViz::ParseDoor(*Json, Door)))
		{
			return false;
		}
		const double Level = (Track[0] + Track[1]) / 1e7;
		// Half the panel's 4.4 cm, and a little.
		const double Highest = Level + 2.25;
		for (const ArchViz::FDoorLeafFile& Leaf : Door.Leaves)
		{
			TestTrue(TEXT("closed where it was built"),
				ArchViz::LeafPose(Door, Leaf.Closed, 0).TransformPosition(Leaf.Closed.Max).Equals(Leaf.Closed.Max, 0.01));
			const double Over = Leaf.Closed.Max.Z - Level;
			for (int32 Step = 1; Step <= 200; ++Step)
			{
				const FTransform Pose = ArchViz::LeafPose(Door, Leaf.Closed, Step / 200.0);
				const FBox Now = Leaf.Closed.TransformBy(Pose);
				// A panel closed above the level track is still coming down
				// for as far as it was above it, upright in its reveal.
				const bool bComingDown = Step / 200.0 * (Track[0] + Track[1] * UE_DOUBLE_HALF_PI) / 1e7 < Over;
				if (bComingDown)
				{
					TestTrue(TEXT("upright while it comes down"), Now.GetSize().Y < 6);
				}
				else if (Now.Max.Z > Highest)
				{
					AddError(FString::Printf(TEXT("%.1f cm above the track at %d"), Now.Max.Z - Level, Step));
					return false;
				}
			}
			const FBox End = Leaf.Closed.TransformBy(ArchViz::LeafPose(Door, Leaf.Closed, 1));
			TestEqual(TEXT("level at the end"), End.GetCenter().Z, Level, 0.1);
		}
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizDoorMaterialTest, "ArchViz.Doors.Material", InteractionFlags)

bool FArchVizDoorMaterialTest::RunTest(const FString&)
{
	FPlayWorld Play;
	AArchVizViewer* Viewer = Play.Viewer();
	const FString Veneer = TEXT("{\"id\":\"m\",\"name\":\"Wood veneer\",\"fidelity\":\"library\",")
		TEXT("\"base_color\":[164,116,72],\"roughness\":400,\"metallic\":0,")
		TEXT("\"tile_size\":{\"width\":609600000,\"height\":1219200000},")
		TEXT("\"textures\":{\"base_color\":\"assets/textures/t.png\"}}");
	if (!TestTrue(TEXT("package"), WriteDoor(SwingDoor(), 0, Veneer)) || !Open(*this, *Viewer))
	{
		return false;
	}
	const ArchViz::FPlacedDoor& Door = Viewer->Loaded().Doors.FindChecked(TEXT("door"));
	const UMaterialInstanceDynamic* Shown = Cast<UMaterialInstanceDynamic>(Door.Meshes[0]->GetMaterial(0));
	if (!TestNotNull(TEXT("a material on the leaf"), Shown))
	{
		return false;
	}
	const auto Scalar = [Shown](const TCHAR* Name) {
		float Value = -1;
		Shown->GetScalarParameterValue(FName(Name), Value);
		return Value;
	};
	UTexture* Map = nullptr;
	Shown->GetTextureParameterValue(FName(TEXT("BaseColorTexture")), Map);
	TestNotNull(TEXT("its texture"), Map);
	TestEqual(TEXT("drawn with it"), Scalar(TEXT("UseBaseColorMap")), 1.0f);
	// By the leaf's own coordinates, so it moves with the leaf, at 24 by 48 in
	// a repeat.
	TestEqual(TEXT("the model's coordinates"), Scalar(TEXT("UseMeshUV")), 1.0f);
	TestEqual(TEXT("repeats a meter across"), Scalar(TEXT("MeshUvScaleU")), 100 / 60.96f, 0.001f);
	TestEqual(TEXT("repeats a meter up"), Scalar(TEXT("MeshUvScaleV")), 100 / 121.92f, 0.001f);
	// The master material has the parameters the plugin sets.
	float Default = 0;
	TestTrue(TEXT("MeshUvScaleU is the material's"),
		Shown->Parent->GetScalarParameterValue(FName(TEXT("MeshUvScaleU")), Default));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizDoorUseTest, "ArchViz.Doors.LookAndWait", InteractionFlags)

bool FArchVizDoorUseTest::RunTest(const FString&)
{
	FPlayWorld Play;
	AArchVizViewer* Viewer = Play.Viewer();
	// Turned a quarter: the wall runs along y.
	if (!TestTrue(TEXT("package"), WriteDoor(SwingDoor(), 1)) || !Open(*this, *Viewer))
	{
		return false;
	}
	TestTrue(TEXT("turned with its element"), LeafBox(*Viewer).GetSize().Y > 80);
	const ArchViz::FPlacedDoor& Door = Viewer->Loaded().Doors.FindChecked(TEXT("door"));
	const FVector Seen = Door.Meshes[0]->Bounds.Origin;
	TestEqual(TEXT("the leaf is looked at"), Viewer->ElementAt(Seen + FVector(300, 0, 0), Seen - FVector(300, 0, 0)),
		FString(TEXT("door")));

	// A player where the leaf would go: it waits, then goes on.
	AArchVizPawn* Pawn = Play.Pawn(Viewer);
	Pawn->SetActorLocation(FVector(-45, 20, 100));
	const FString Slot = Viewer->SlotsOf(TEXT("door"))[0];
	FString Status;
	Viewer->Cycle(Slot, Status);
	Viewer->MoveDoors(2 * ArchViz::DoorSeconds);
	const double At = Door.At;
	TestTrue(TEXT("held by the player"), At < 1);
	const FBox Held = LeafBox(*Viewer);
	const UCapsuleComponent* Capsule = Pawn->GetCapsuleComponent();
	TestFalse(TEXT("not inside the player"),
		Door.Boxes[0]->OverlapComponent(Pawn->GetActorLocation(), FQuat::Identity,
			FCollisionShape::MakeCapsule(Capsule->GetScaledCapsuleRadius() - 2,
				Capsule->GetScaledCapsuleHalfHeight() - 2)));
	Pawn->SetActorLocation(FVector(500, 500, 100));
	Viewer->MoveDoors(2 * ArchViz::DoorSeconds);
	TestEqual(TEXT("open once clear"), Door.At, 1.0);

	// A reload closes it: what is open is not kept.
	TestTrue(TEXT("reloads"), Viewer->Reload(Status));
	TestEqual(TEXT("closed after a reload"), Viewer->Prompt(Slot).Value, FString(TEXT("closed")));
	return true;
}

#endif
