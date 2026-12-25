// SPDX-License-Identifier: MIT
// Each side of a wall has its own material options (T-584, DEC-200): E
// changes the side looked at, and selections.json names the face.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "ArchVizSceneLoader.h"
#include "HAL/PlatformFileManager.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "ProceduralMeshComponent.h"

namespace ArchViz::Tests
{
	// Defined in ArchVizBridgeTests.cpp.
	void AppendU32(TArray<uint8>& Out, uint32 Value);
}

namespace
{
	using namespace ArchViz::Tests::Interaction;

	/**
	 * A wall as the exporter writes one, cut down to a panel a face and the
	 * top: along x from 0 to 1 m and up to 2 m, its left face 0.1 m north and
	 * its right face on the x axis.
	 */
	TArray<uint8> WallGlb(const TCHAR* LeftFace = TEXT("left"))
	{
		// World corners; glTF is (x, z, -y).
		const float World[12][3] = {
			{ 0, 0.1f, 0 }, { 0, 0.1f, 2 }, { 1, 0.1f, 2 }, { 1, 0.1f, 0 },
			{ 0, 0, 0 }, { 1, 0, 0 }, { 1, 0, 2 }, { 0, 0, 2 },
			{ 0, 0, 2 }, { 1, 0, 2 }, { 1, 0.1f, 2 }, { 0, 0.1f, 2 },
		};
		float Positions[36];
		for (int32 I = 0; I < 12; ++I)
		{
			Positions[3 * I] = World[I][0];
			Positions[3 * I + 1] = World[I][2];
			Positions[3 * I + 2] = -World[I][1];
		}
		uint32 Indices[18];
		for (uint32 Quad = 0; Quad < 3; ++Quad)
		{
			const uint32 Corners[6] = { 0, 1, 2, 0, 2, 3 };
			for (int32 I = 0; I < 6; ++I)
			{
				Indices[6 * Quad + I] = 4 * Quad + Corners[I];
			}
		}
		FString Json = FString::Printf(
			TEXT("{\"asset\":{\"version\":\"2.0\"},\"meshes\":[{\"primitives\":[")
			TEXT("{\"attributes\":{\"POSITION\":0},\"indices\":1,\"extras\":{\"face\":\"%s\"}},")
			TEXT("{\"attributes\":{\"POSITION\":0},\"indices\":2,\"extras\":{\"face\":\"right\"}},")
			TEXT("{\"attributes\":{\"POSITION\":0},\"indices\":3}]}],")
			TEXT("\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":12,\"type\":\"VEC3\"},")
			TEXT("{\"bufferView\":1,\"componentType\":5125,\"count\":6,\"type\":\"SCALAR\"},")
			TEXT("{\"bufferView\":2,\"componentType\":5125,\"count\":6,\"type\":\"SCALAR\"},")
			TEXT("{\"bufferView\":3,\"componentType\":5125,\"count\":6,\"type\":\"SCALAR\"}],")
			TEXT("\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":144},")
			TEXT("{\"buffer\":0,\"byteOffset\":144,\"byteLength\":24},")
			TEXT("{\"buffer\":0,\"byteOffset\":168,\"byteLength\":24},")
			TEXT("{\"buffer\":0,\"byteOffset\":192,\"byteLength\":24}],")
			TEXT("\"buffers\":[{\"byteLength\":216}]}"),
			LeftFace);
		while (Json.Len() % 4 != 0)
		{
			Json.AppendChar(TEXT(' '));
		}
		TArray<uint8> Out = { 'g', 'l', 'T', 'F' };
		ArchViz::Tests::AppendU32(Out, 2);
		ArchViz::Tests::AppendU32(Out, 12 + 8 + Json.Len() + 8 + 216);
		ArchViz::Tests::AppendU32(Out, Json.Len());
		Out.Append({ 'J', 'S', 'O', 'N' });
		const FTCHARToUTF8 Utf8(*Json);
		Out.Append(reinterpret_cast<const uint8*>(Utf8.Get()), Utf8.Length());
		ArchViz::Tests::AppendU32(Out, 216);
		Out.Append({ 'B', 'I', 'N', 0 });
		Out.Append(reinterpret_cast<const uint8*>(Positions), sizeof(Positions));
		Out.Append(reinterpret_cast<const uint8*>(Indices), sizeof(Indices));
		return Out;
	}

	FString FaceSlot(const TCHAR* Id, const TCHAR* Face, const TCHAR* A, const TCHAR* B)
	{
		return FString::Printf(
			TEXT("{\"id\":\"%s\",\"owner\":\"wall\",\"kind\":\"material\",\"face\":\"%s\",")
			TEXT("\"options\":[\"%s\",\"%s\"],\"selected\":\"%s\"}"),
			Id, Face, A, B, A);
	}

	/** A wall with options on each face. */
	FString WallScene()
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
			TEXT("\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"Test\"},\"fiducials\":[],")
			TEXT("\"elements\":[{\"id\":\"wall\",\"kind\":\"wall\",\"label\":\"W-001\",")
			TEXT("\"mesh\":\"assets/wall.glb\",\"translation\":[0,0,0],")
			TEXT("\"material_slots\":{\"left\":\"m0\",\"right\":\"m9\"}}],")
			TEXT("\"variant_slots\":[%s,%s]}"),
			*FaceSlot(TEXT("sl"), TEXT("left"), TEXT("m1"), TEXT("m2")),
			*FaceSlot(TEXT("sr"), TEXT("right"), TEXT("m3"), TEXT("m4")));
	}

	/** Whether section `Section` of the wall is drawn in the material's color. */
	bool Painted(const AArchVizViewer& Viewer, int32 Section, const TCHAR* Material)
	{
		UPrimitiveComponent* Mesh = Cast<UPrimitiveComponent>(Viewer.Loaded().Elements.FindRef(TEXT("wall")));
		UMaterialInstanceDynamic* Instance =
			Mesh ? Cast<UMaterialInstanceDynamic>(Mesh->GetMaterial(Section)) : nullptr;
		FLinearColor Color;
		return Instance && Instance->GetVectorParameterValue(FName(TEXT("Color")), Color) &&
			Color.Equals(ArchViz::StandInColor(Material), 1e-3f);
	}

	FString Written(const TCHAR* Left, const TCHAR* Right)
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"project\":\"p\",\"selections\":[")
			TEXT("{\"slot\":\"sl\",\"selected\":\"%s\",\"document\":\"m1\",\"face\":\"left\"},")
			TEXT("{\"slot\":\"sr\",\"selected\":\"%s\",\"document\":\"m3\",\"face\":\"right\"}]}"),
			Left, Right);
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizWallFacesTest, "ArchViz.WallFaces", InteractionFlags)

bool FArchVizWallFacesTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"),
			WritePackage(WallScene()) &&
				FFileHelper::SaveArrayToFile(WallGlb(), *(PackageDir() / TEXT("assets/wall.glb"))) &&
				ArchViz::Tests::Seal(PackageDir())) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	TestTrue(TEXT("the left face shows its slot"), Painted(*Viewer, 0, TEXT("m1")));
	TestTrue(TEXT("the right face its own"), Painted(*Viewer, 1, TEXT("m3")));
	TestTrue(TEXT("the top goes with the left"), Painted(*Viewer, 2, TEXT("m1")));

	// World north is UE -y: the left face is at y = -10, the right at 0.
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Pawn->Stand(FVector(50, -300, 100), 0, 90);
	Pawn->Interact();
	TestEqual(TEXT("says the face"), Pawn->GetStatus(),
		FString(TEXT("W-001 left face material option 2 of 2")));
	TestTrue(TEXT("the left changed"), Painted(*Viewer, 0, TEXT("m2")));
	TestTrue(TEXT("the right did not"), Painted(*Viewer, 1, TEXT("m3")));
	TestTrue(TEXT("the top followed the left"), Painted(*Viewer, 2, TEXT("m2")));
	TestEqual(TEXT("written with the face"), Selections(), Written(TEXT("m2"), TEXT("m3")));

	Pawn->Stand(FVector(50, 300, 100), 0, -90);
	Pawn->Interact();
	TestEqual(TEXT("the other side"), Pawn->GetStatus(),
		FString(TEXT("W-001 right face material option 2 of 2")));
	TestTrue(TEXT("the right changed"), Painted(*Viewer, 1, TEXT("m4")));
	TestTrue(TEXT("the left stayed"), Painted(*Viewer, 0, TEXT("m2")));
	TestEqual(TEXT("both written"), Selections(), Written(TEXT("m2"), TEXT("m4")));

	// The top is neither side.
	FString Face = TEXT("?");
	TestEqual(TEXT("the top is hit"),
		Viewer->ElementAt(FVector(50, -5, 400), FVector(50, -5, 0), &Face), FString(TEXT("wall")));
	TestEqual(TEXT("on no face"), Face, FString());
	TestEqual(TEXT("and offers neither"), Viewer->SlotsOf(TEXT("wall"), &Face), TArray<FString>());

	ArchViz::FMesh Mesh;
	FString Error;
	TestFalse(TEXT("a face that is no side"), ArchViz::ReadGlb(WallGlb(TEXT("top")), Mesh, Error));
	return true;
}

/**
 * The exporter's own room (`-ArchVizFaceRoom=`, from xtask): at each bookmark
 * E changes the face of the wall in front, inside then outside.
 */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizWallFacesRoomTest, "ArchViz.WallFacesRoom", InteractionFlags)

bool FArchVizWallFacesRoomTest::RunTest(const FString&)
{
	FString Room;
	if (!TestTrue(TEXT("-ArchVizFaceRoom="), FParse::Value(FCommandLine::Get(), TEXT("ArchVizFaceRoom="), Room)))
	{
		return false;
	}
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	FString Error;
	// A copy, so E writes its selections beside the copy.
	const FString Copy = PackageDir() / TEXT("faces");
	IFileManager::Get().DeleteDirectory(*Copy, false, true);
	if (!TestTrue(TEXT("copied"), FPlatformFileManager::Get().GetPlatformFile().CopyDirectoryTree(*Copy, *Room, true)) ||
		!TestTrue(TEXT("opens"), Viewer->Open(Copy, Error)) ||
		!TestEqual(TEXT("bookmarks"), Viewer->Loaded().Scene.Bookmarks.Num(), 4))
	{
		AddError(Error);
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	TArray<FString> Said;
	for (const ArchViz::FBookmark& Bookmark : Viewer->Loaded().Scene.Bookmarks)
	{
		Pawn->Stand(Bookmark.Eye, Bookmark.FloorZ, Bookmark.Yaw);
		Pawn->Interact();
		Said.Add(Pawn->GetStatus());
		const TCHAR* Face = Said.Num() % 2 == 1 ? TEXT("left face") : TEXT("right face");
		TestTrue(*FString::Printf(TEXT("%s: %s"), *Bookmark.Name, *Said.Last()),
			Said.Last().Contains(Face) && Said.Last().Contains(TEXT("option 2 of 2")));
	}
	return true;
}

#endif
