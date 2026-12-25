// SPDX-License-Identifier: MIT

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizSeal.h"
#include "ArchVizSceneLoader.h"
#include "ArchVizScenePackage.h"
#include "Components/SceneComponent.h"
#include "Engine/Engine.h"
#include "Engine/World.h"
#include "GameFramework/Actor.h"
#include "HAL/FileManager.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

// Shared with ArchVizSpikeTests.cpp.
namespace ArchViz::Tests
{
	void AppendU32(TArray<uint8>& Out, uint32 Value)
	{
		for (int32 Shift = 0; Shift < 32; Shift += 8)
		{
			Out.Add(static_cast<uint8>(Value >> Shift));
		}
	}

	/**
	 * A GLB as the exporter writes one: a tetrahedron with legs of 1, 2 and
	 * 3 m along world X, Y and Z, wound counterclockwise seen from outside.
	 */
	TArray<uint8> TetrahedronGlb()
	{
		// glTF = (x, z, -y): the world points (0,0,0), (1,0,0), (0,2,0), (0,0,3).
		const float Positions[12] = { 0, 0, 0, 1, 0, 0, 0, 0, -2, 0, 3, 0 };
		const uint32 Indices[12] = { 0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3 };
		FString Json = TEXT("{\"asset\":{\"version\":\"2.0\"},")
			TEXT("\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0},\"indices\":1}]}],")
			TEXT("\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"},")
			TEXT("{\"bufferView\":1,\"componentType\":5125,\"count\":12,\"type\":\"SCALAR\"}],")
			TEXT("\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":48},")
			TEXT("{\"buffer\":0,\"byteOffset\":48,\"byteLength\":48}],")
			TEXT("\"buffers\":[{\"byteLength\":96}]}");
		while (Json.Len() % 4 != 0)
		{
			Json.AppendChar(TEXT(' '));
		}
		TArray<uint8> Out = { 'g', 'l', 'T', 'F' };
		AppendU32(Out, 2);
		AppendU32(Out, 12 + 8 + Json.Len() + 8 + 96);
		AppendU32(Out, Json.Len());
		Out.Append({ 'J', 'S', 'O', 'N' });
		const FTCHARToUTF8 Utf8(*Json);
		Out.Append(reinterpret_cast<const uint8*>(Utf8.Get()), Utf8.Length());
		AppendU32(Out, 96);
		Out.Append({ 'B', 'I', 'N', 0 });
		Out.Append(reinterpret_cast<const uint8*>(Positions), sizeof(Positions));
		Out.Append(reinterpret_cast<const uint8*>(Indices), sizeof(Indices));
		return Out;
	}

	/** scene.json with one fiducial and one element placed at world (1, 2, 0) m. */
	FString SceneJson(const TCHAR* Mesh)
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
			TEXT("\"coordinate_system\":{\"handedness\":\"right\",\"x\":\"east\",\"y\":\"north\",\"z\":\"up\"},")
			TEXT("\"fiducials\":[{\"name\":\"F-C\",\"x\":6096000000,\"y\":2438400000,\"z\":0}],")
			TEXT("\"elements\":[{\"id\":\"e1\",\"kind\":\"wall\",\"mesh\":\"%s\",")
			TEXT("\"translation\":[1000000000,2000000000,0]}]}"),
			Mesh);
	}
}

namespace
{
	using ArchViz::Tests::SceneJson;
	using ArchViz::Tests::TetrahedronGlb;

	constexpr EAutomationTestFlags TestFlags =
		EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter;

	/** Six times the enclosed volume by the right-hand rule on the numbers. */
	double SignedVolume(const ArchViz::FMesh& Mesh)
	{
		double Sum = 0;
		for (int32 I = 0; I + 2 < Mesh.Indices.Num(); I += 3)
		{
			const FVector A = Mesh.Positions[Mesh.Indices[I]];
			const FVector B = Mesh.Positions[Mesh.Indices[I + 1]];
			const FVector C = Mesh.Positions[Mesh.Indices[I + 2]];
			Sum += FVector::DotProduct(A, FVector::CrossProduct(B, C));
		}
		return Sum;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMappingTest, "ArchViz.Mapping", TestFlags)

bool FArchVizMappingTest::RunTest(const FString&)
{
	// F-C of the L-room: (240, 96, 0) in.
	TestEqual(TEXT("UE = (x, -y, z) in cm"),
		ArchViz::WorldNmToUe(6096000000.0, 2438400000.0, 10000000.0), FVector(609.6, -243.84, 1.0), 1e-4f);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizGlbTest, "ArchViz.Glb", TestFlags)

bool FArchVizGlbTest::RunTest(const FString&)
{
	ArchViz::FMesh Mesh;
	FString Error;
	if (!TestTrue(TEXT("reads"), ArchViz::ReadGlb(TetrahedronGlb(), Mesh, Error)))
	{
		return false;
	}
	TestEqual(TEXT("vertices"), Mesh.Positions.Num(), 4);
	TestEqual(TEXT("indices"), Mesh.Indices.Num(), 12);
	if (Mesh.Positions.Num() != 4 || Mesh.Indices.Num() != 12)
	{
		return false;
	}
	TestEqual(TEXT("east"), Mesh.Positions[1], FVector(100, 0, 0), 1e-4f);
	TestEqual(TEXT("north is -Y"), Mesh.Positions[2], FVector(0, -200, 0), 1e-4f);
	TestEqual(TEXT("up"), Mesh.Positions[3], FVector(0, 0, 300), 1e-4f);
	// UE's front faces have the right-hand normal pointing inward, so an
	// outward-facing solid has a negative signed volume: 1 * 2 * 3 m.
	TestEqual(TEXT("front faces point out"), SignedVolume(Mesh), -6.0e6, 1.0);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizGlbRejectTest, "ArchViz.GlbRejectsBadBytes", TestFlags)

bool FArchVizGlbRejectTest::RunTest(const FString&)
{
	ArchViz::FMesh Mesh;
	const TArray<uint8> Good = TetrahedronGlb();
	for (const int32 Length : { 0, 11, 40, Good.Num() - 4 })
	{
		FString Error;
		TestFalse(TEXT("truncated"), ArchViz::ReadGlb(MakeArrayView(Good.GetData(), Length), Mesh, Error));
		TestFalse(TEXT("truncated says why"), Error.IsEmpty());
	}
	TArray<uint8> BadIndex = Good;
	BadIndex[BadIndex.Num() - 4] = 4;
	FString Error;
	TestFalse(TEXT("index past the vertices"), ArchViz::ReadGlb(BadIndex, Mesh, Error));
	TestFalse(TEXT("index says why"), Error.IsEmpty());
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSceneTest, "ArchViz.Scene", TestFlags)

bool FArchVizSceneTest::RunTest(const FString&)
{
	ArchViz::FScene Scene;
	FString Error;
	if (!TestTrue(TEXT("parses"), ArchViz::ParseScene(SceneJson(TEXT("assets/e1.glb")), Scene, Error)))
	{
		return false;
	}
	if (!TestEqual(TEXT("fiducials"), Scene.Fiducials.Num(), 1) ||
		!TestEqual(TEXT("elements"), Scene.Elements.Num(), 1))
	{
		return false;
	}
	TestEqual(TEXT("name"), Scene.Fiducials[0].Name, FString(TEXT("F-C")));
	TestEqual(TEXT("fiducial"), Scene.Fiducials[0].Position, FVector(609.6, -243.84, 0), 1e-4f);
	TestEqual(TEXT("translation"), Scene.Elements[0].Translation, FVector(100, -200, 0), 1e-4f);
	TestEqual(TEXT("mesh"), Scene.Elements[0].Mesh, FString(TEXT("assets/e1.glb")));

	for (const TCHAR* Bad : { TEXT("../e1.glb"), TEXT("C:/e1.glb"), TEXT("/e1.glb") })
	{
		TestFalse(TEXT("mesh outside the package"), ArchViz::ParseScene(SceneJson(Bad), Scene, Error));
	}
	TestFalse(TEXT("another schema version"), ArchViz::ParseScene(
		SceneJson(TEXT("assets/e1.glb")).Replace(TEXT("\"schema_version\":1"), TEXT("\"schema_version\":2")),
		Scene, Error));
	TestFalse(TEXT("not JSON"), ArchViz::ParseScene(TEXT("{"), Scene, Error));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizItemNameTest, "ArchViz.ItemNames", TestFlags)

bool FArchVizItemNameTest::RunTest(const FString&)
{
	// T-618: `name` is the label, or the item's own name.
	const TCHAR* Json = TEXT("{\"schema_version\":1,\"unit\":\"nanometer\","
		"\"coordinate_system\":{\"handedness\":\"right\"},\"fiducials\":[],\"elements\":["
		"{\"id\":\"a\",\"kind\":\"occurrence\",\"label\":\"EQ-001\",\"name\":\"Old Reliable\","
		"\"translation\":[0,0,0],\"occurrence\":{\"element_type\":\"t\"},\"material_slots\":{},\"collision\":[]},"
		"{\"id\":\"b\",\"kind\":\"occurrence\",\"label\":\"EQ-002\",\"name\":\"EQ-002\","
		"\"translation\":[0,0,0],\"occurrence\":{\"element_type\":\"t\"},\"material_slots\":{},\"collision\":[]}],"
		"\"proposed_items\":[{\"entity\":\"a\",\"label\":\"EQ-001\",\"field\":\"/clearance/front\","
		"\"proposed_display\":\"1'\"},{\"entity\":\"b\",\"label\":\"EQ-002\",\"field\":\"/clearance/front\","
		"\"proposed_display\":\"1'\"}]}");
	ArchViz::FScene Scene;
	FString Error;
	if (!TestTrue(*Error, ArchViz::ParseScene(Json, Scene, Error)) ||
		!TestEqual(TEXT("elements"), Scene.Elements.Num(), 2) ||
		!TestEqual(TEXT("proposed"), Scene.Proposed.Num(), 2))
	{
		return false;
	}
	TestEqual(TEXT("own name and label"), Scene.Elements[0].Title(), FString(TEXT("Old Reliable (EQ-001)")));
	TestEqual(TEXT("label alone"), Scene.Elements[1].Title(), FString(TEXT("EQ-002")));
	TestEqual(TEXT("the Proposed list names it"), Scene.Proposed[0].Subject, FString(TEXT("Old Reliable (EQ-001)")));
	TestEqual(TEXT("or its label"), Scene.Proposed[1].Subject, FString(TEXT("EQ-002")));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLoaderTest, "ArchViz.Loader", TestFlags)

bool FArchVizLoaderTest::RunTest(const FString&)
{
	const FString Dir = FPaths::ProjectSavedDir() / TEXT("ArchVizTest");
	IFileManager::Get().DeleteDirectory(*Dir, false, true);
	if (!TestTrue(TEXT("writes"),
			FFileHelper::SaveStringToFile(SceneJson(TEXT("assets/e1.glb")), *(Dir / TEXT("scene.json")),
				FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) &&
				FFileHelper::SaveArrayToFile(TetrahedronGlb(), *(Dir / TEXT("assets/e1.glb"))) &&
				ArchViz::Tests::Seal(Dir)))
	{
		return false;
	}

	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	FWorldContext& Context = GEngine->CreateNewWorldContext(EWorldType::Game);
	Context.SetCurrentWorld(World);
	AActor* Owner = World->SpawnActor<AActor>();
	ArchViz::FLoadResult Result;
	FString Error;
	const bool Loaded = ArchViz::MakeBufferLoader()->Load(Dir, *Owner, Result, Error);
	TestTrue(*FString::Printf(TEXT("loads: %s"), *Error), Loaded);
	USceneComponent* const* Fiducial = Result.Fiducials.Find(TEXT("F-C"));
	USceneComponent* const* Element = Result.Elements.Find(TEXT("e1"));
	if (TestNotNull(TEXT("fiducial component"), Fiducial))
	{
		TestEqual(TEXT("fiducial world position"),
			(*Fiducial)->GetComponentLocation(), FVector(609.6, -243.84, 0), 1e-4f);
	}
	if (TestNotNull(TEXT("element component"), Element))
	{
		const FBox Box = (*Element)->Bounds.GetBox();
		TestEqual(TEXT("mesh min"), Box.Min, FVector(100, -400, 0), 1e-3f);
		TestEqual(TEXT("mesh max"), Box.Max, FVector(200, -200, 300), 1e-3f);
	}
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

#endif
