// SPDX-License-Identifier: MIT
// What the S-2 spike (T-402) adds to the plugin.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizRuntime.h"
#include "ArchVizSceneLoader.h"
#include "ArchVizScenePackage.h"
#include "Components/PointLightComponent.h"
#include "Components/RectLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/Engine.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "GameFramework/Actor.h"
#include "HAL/FileManager.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "ProceduralMeshComponent.h"
#include "StaticMeshResources.h"

namespace ArchViz::Tests
{
	// Defined in ArchVizBridgeTests.cpp.
	TArray<uint8> TetrahedronGlb();
	FString SceneJson(const TCHAR* Mesh);
}

namespace
{
	constexpr EAutomationTestFlags SpikeFlags =
		EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter;

	/** A world that is destroyed with the test. */
	struct FTestWorld
	{
		UWorld* World = nullptr;
		AActor* Owner = nullptr;

		FTestWorld()
		{
			World = UWorld::CreateWorld(EWorldType::Game, false);
			FWorldContext& Context = GEngine->CreateNewWorldContext(EWorldType::Game);
			Context.SetCurrentWorld(World);
			Owner = World->SpawnActor<AActor>();
			USceneComponent* Root = NewObject<USceneComponent>(Owner);
			Owner->SetRootComponent(Root);
			Root->RegisterComponent();
		}

		~FTestWorld()
		{
			GEngine->DestroyWorldContext(World);
			World->DestroyWorld(false);
		}

		/** What a vertical trace through (X, Y) hits first, and where. */
		UPrimitiveComponent* Down(double X, double Y, double& Z) const
		{
			FHitResult Hit;
			if (!World->LineTraceSingleByChannel(Hit, FVector(X, Y, 1000), FVector(X, Y, -1000), ECC_Visibility))
			{
				return nullptr;
			}
			Z = Hit.ImpactPoint.Z;
			return Hit.GetComponent();
		}
	};

	/** An L-shaped slab: 4 m by 4 m less its north-east 2 m square. */
	ArchViz::FScene LShapedScene()
	{
		ArchViz::FScene Scene;
		ArchViz::FElement Slab;
		Slab.Id = TEXT("slab");
		Slab.Kind = TEXT("slab");
		ArchViz::FPrism Prism;
		Prism.Outline = { { 0, 0 }, { 400, 0 }, { 400, 200 }, { 200, 200 }, { 200, 400 }, { 0, 400 } };
		Prism.ZMin = -10;
		Prism.ZMax = 5;
		Slab.Collision.Add(Prism);
		Scene.Elements.Add(Slab);
		return Scene;
	}

	bool WritePackage(const FString& Dir)
	{
		IFileManager::Get().DeleteDirectory(*Dir, false, true);
		return FFileHelper::SaveStringToFile(ArchViz::Tests::SceneJson(TEXT("assets/e1.glb")),
				   *(Dir / TEXT("scene.json")), FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) &&
			FFileHelper::SaveArrayToFile(ArchViz::Tests::TetrahedronGlb(), *(Dir / TEXT("assets/e1.glb")));
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSceneSpikeFieldsTest, "ArchViz.SceneSpikeFields", SpikeFlags)

bool FArchVizSceneSpikeFieldsTest::RunTest(const FString&)
{
	const FString Json = TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
		TEXT("\"coordinate_system\":{\"handedness\":\"right\"},\"fiducials\":[],")
		TEXT("\"elements\":[{\"id\":\"w\",\"kind\":\"wall\",\"mesh\":null,\"translation\":[0,0,0],")
		TEXT("\"material_slots\":{\"left\":\"m1\",\"right\":\"m2\"},")
		TEXT("\"collision\":[{\"outline\":[[0,0],[1000000000,0],[1000000000,500000000]],")
		TEXT("\"z_min\":0,\"z_max\":2000000000}]}],")
		TEXT("\"lights\":[{\"id\":\"l\",\"kind\":\"spot\",\"lumens\":800,\"kelvin\":3500,")
		TEXT("\"position\":[1000000000,2000000000,3000000000]}]}");
	ArchViz::FScene Scene;
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("parses: %s"), *Error), ArchViz::ParseScene(Json, Scene, Error)) ||
		!TestEqual(TEXT("elements"), Scene.Elements.Num(), 1))
	{
		return false;
	}
	const ArchViz::FElement& Wall = Scene.Elements[0];
	TestEqual(TEXT("slots"), Wall.MaterialSlots.Num(), 2);
	TestEqual(TEXT("right"), Wall.MaterialSlots.FindRef(TEXT("right")), FString(TEXT("m2")));
	if (TestEqual(TEXT("prisms"), Wall.Collision.Num(), 1) &&
		TestEqual(TEXT("corners"), Wall.Collision[0].Outline.Num(), 3))
	{
		TestEqual(TEXT("north is -Y"), Wall.Collision[0].Outline[2], FVector2D(100, -50));
		TestEqual(TEXT("height"), Wall.Collision[0].ZMax, 200.0);
	}
	if (TestEqual(TEXT("lights"), Scene.Lights.Num(), 1))
	{
		TestTrue(TEXT("kind"), Scene.Lights[0].Kind == ArchViz::ELight::Spot);
		TestEqual(TEXT("lumens"), Scene.Lights[0].Lumens, 800.0);
		TestEqual(TEXT("kelvin"), Scene.Lights[0].Kelvin, 3500.0);
		TestEqual(TEXT("position"), Scene.Lights[0].Position, FVector(100, -200, 300), 1e-4f);
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizCollisionTest, "ArchViz.Collision", SpikeFlags)

bool FArchVizCollisionTest::RunTest(const FString&)
{
	FTestWorld Test;
	TMap<FString, UPrimitiveComponent*> Solids;
	ArchViz::AddCollision(*Test.Owner, LShapedScene(), Solids);
	UPrimitiveComponent* const* Slab = Solids.Find(TEXT("slab"));
	if (!TestNotNull(TEXT("slab collision"), Slab))
	{
		return false;
	}
	// New bodies enter the world's query structure with the next physics step,
	// which a test world takes only when told to simulate.
	Test.World->bShouldSimulatePhysics = true;
	Test.World->Tick(LEVELTICK_All, 0.016f);
	for (const FVector2D& At : { FVector2D(100, 100), FVector2D(300, 100), FVector2D(100, 300) })
	{
		double Z = 0;
		TestTrue(TEXT("hit inside"), Test.Down(At.X, At.Y, Z) == *Slab);
		TestEqual(TEXT("at the top"), Z, 5.0, 0.1);
	}
	double Z = 0;
	TestNull(TEXT("the notch is open"), Test.Down(300, 300, Z));
	TestNull(TEXT("outside is open"), Test.Down(500, 100, Z));
	// The sides block too: from the notch, heading west, the inner side.
	FHitResult Side;
	TestTrue(TEXT("a side blocks"),
		Test.World->LineTraceSingleByChannel(Side, FVector(300, 300, 0), FVector(100, 300, 0), ECC_Visibility));
	TestEqual(TEXT("at the notch"), Side.ImpactPoint.X, 200.0, 0.1);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLightsTest, "ArchViz.Lights", SpikeFlags)

bool FArchVizLightsTest::RunTest(const FString&)
{
	FTestWorld Test;
	ArchViz::FScene Scene;
	for (const TPair<const TCHAR*, ArchViz::ELight>& Pair : { TPair<const TCHAR*, ArchViz::ELight>(TEXT("p"), ArchViz::ELight::Point),
			 TPair<const TCHAR*, ArchViz::ELight>(TEXT("s"), ArchViz::ELight::Spot),
			 TPair<const TCHAR*, ArchViz::ELight>(TEXT("r"), ArchViz::ELight::Rect) })
	{
		Scene.Lights.Add({ Pair.Key, Pair.Value, 800, 3500, FVector(1, 2, 300) });
	}
	TMap<FString, ULightComponent*> Lights;
	ArchViz::AddLights(*Test.Owner, Scene, Lights);
	if (!TestEqual(TEXT("lights"), Lights.Num(), 3))
	{
		return false;
	}
	TestTrue(TEXT("point"), Lights[TEXT("p")]->IsA<UPointLightComponent>() && !Lights[TEXT("p")]->IsA<USpotLightComponent>());
	TestTrue(TEXT("spot"), Lights[TEXT("s")]->IsA<USpotLightComponent>());
	TestTrue(TEXT("rect"), Lights[TEXT("r")]->IsA<URectLightComponent>());
	for (const TPair<FString, ULightComponent*>& Pair : Lights)
	{
		ULocalLightComponent* Light = CastChecked<ULocalLightComponent>(Pair.Value);
		TestTrue(TEXT("lumens units"), Light->IntensityUnits == ELightUnits::Lumens);
		TestEqual(TEXT("lumens"), Light->Intensity, 800.0f);
		TestTrue(TEXT("temperature on"), Light->bUseTemperature != 0);
		TestEqual(TEXT("kelvin"), Light->Temperature, 3500.0f);
		TestEqual(TEXT("position"), Light->GetComponentLocation(), FVector(1, 2, 300), 1e-3f);
	}
	TestEqual(TEXT("spot points down"), Lights[TEXT("s")]->GetForwardVector(), FVector(0, 0, -1), 1e-3f);
	TestEqual(TEXT("rect points down"), Lights[TEXT("r")]->GetForwardVector(), FVector(0, 0, -1), 1e-3f);
	return true;
}

/**
 * A light sits on a face of the fixture that carries it (spec 12.4), so that
 * fixture would shadow its own light.
 */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizFixtureShadowTest, "ArchViz.FixtureShadows", SpikeFlags)

bool FArchVizFixtureShadowTest::RunTest(const FString&)
{
	FTestWorld Test;
	TMap<FString, USceneComponent*> Elements;
	for (const TCHAR* Id : { TEXT("fixture"), TEXT("box") })
	{
		UStaticMeshComponent* Mesh = NewObject<UStaticMeshComponent>(Test.Owner);
		Mesh->SetupAttachment(Test.Owner->GetRootComponent());
		Mesh->RegisterComponent();
		Elements.Add(Id, Mesh);
	}
	ArchViz::FScene Scene;
	Scene.Lights.Add({ TEXT("fixture"), ArchViz::ELight::Point, 800, 3500, FVector(0, 0, 300) });
	// A light whose fixture draws nothing is left alone.
	Scene.Lights.Add({ TEXT("bare"), ArchViz::ELight::Point, 800, 3500, FVector(0, 0, 300) });
	ArchViz::StopFixtureShadows(Scene, Elements);
	TestFalse(TEXT("the fixture"), CastChecked<UPrimitiveComponent>(Elements[TEXT("fixture")])->CastShadow != 0);
	TestTrue(TEXT("another element"), CastChecked<UPrimitiveComponent>(Elements[TEXT("box")])->CastShadow != 0);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSwapTest,"ArchViz.MaterialSwap", SpikeFlags)

bool FArchVizSwapTest::RunTest(const FString&)
{
	const FLinearColor One = ArchViz::StandInColor(TEXT("m1"));
	const FLinearColor Two = ArchViz::StandInColor(TEXT("m2"));
	TestEqual(TEXT("same id, same color"), ArchViz::StandInColor(TEXT("m1")), One);
	TestFalse(TEXT("another id, another color"), One.Equals(Two));

	FTestWorld Test;
	const FString Dir = FPaths::ProjectSavedDir() / TEXT("ArchVizSwapTest");
	ArchViz::FLoadResult Loaded;
	FString Error;
	if (!TestTrue(TEXT("writes"), WritePackage(Dir)) ||
		!TestTrue(TEXT("loads"), ArchViz::MakeBufferLoader()->Load(Dir, *Test.Owner, Loaded, Error)))
	{
		return false;
	}
	UPrimitiveComponent* Mesh = Cast<UPrimitiveComponent>(Loaded.Elements.FindRef(TEXT("e1")));
	if (!TestNotNull(TEXT("mesh"), Mesh))
	{
		return false;
	}
	for (const TCHAR* Id : { TEXT("m1"), TEXT("m2") })
	{
		TestTrue(TEXT("swaps"), ArchViz::SetStandInMaterial(*Mesh, Id));
		UMaterialInstanceDynamic* Material = Cast<UMaterialInstanceDynamic>(Mesh->GetMaterial(0));
		FLinearColor Color = FLinearColor::Black;
		if (TestNotNull(TEXT("instance"), Material))
		{
			TestTrue(TEXT("has Color"), Material->GetVectorParameterValue(FName(TEXT("Color")), Color));
			TestTrue(TEXT("color of the id"), Color.Equals(ArchViz::StandInColor(Id)));
		}
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizGltfLoaderTest, "ArchViz.GltfLoader", SpikeFlags)

bool FArchVizGltfLoaderTest::RunTest(const FString&)
{
	FTestWorld Test;
	const FString Dir = FPaths::ProjectSavedDir() / TEXT("ArchVizGltfTest");
	ArchViz::FLoadResult Loaded;
	FString Error;
	if (!TestTrue(TEXT("writes"), WritePackage(Dir)))
	{
		return false;
	}
	const bool bLoaded = ArchViz::MakeGltfLoader()->Load(Dir, *Test.Owner, Loaded, Error);
	TestTrue(*FString::Printf(TEXT("loads: %s"), *Error), bLoaded);
	UStaticMeshComponent* Mesh = Cast<UStaticMeshComponent>(Loaded.Elements.FindRef(TEXT("e1")));
	if (!TestNotNull(TEXT("static mesh component"), Mesh) || !TestNotNull(TEXT("mesh"), Mesh->GetStaticMesh().Get()))
	{
		return false;
	}
	// The same place as path C puts it.
	const FBox Box = Mesh->Bounds.GetBox();
	TestEqual(TEXT("min"), Box.Min, FVector(100, -400, 0), 1e-2f);
	TestEqual(TEXT("max"), Box.Max, FVector(200, -200, 300), 1e-2f);
	TestTrue(TEXT("no collision from the mesh"), !Mesh->IsCollisionEnabled());

	// Front faces out: a negative signed volume of 1 * 2 * 3 m.
	const FStaticMeshLODResources& Lod = Mesh->GetStaticMesh()->GetRenderData()->LODResources[0];
	const FIndexArrayView Indices = Lod.IndexBuffer.GetArrayView();
	double Volume = 0;
	for (int32 I = 0; I + 2 < Indices.Num(); I += 3)
	{
		const auto At = [&](int32 K) {
			return FVector(Lod.VertexBuffers.PositionVertexBuffer.VertexPosition(Indices[K]));
		};
		Volume += FVector::DotProduct(At(I), FVector::CrossProduct(At(I + 1), At(I + 2)));
	}
	TestEqual(TEXT("front faces point out"), Volume, -6.0e6, 100.0);
	// The package has no normals, so each corner carries its own face's, as
	// in path C. A normal shared between faces shades them black.
	int32 Wrong = 0;
	for (int32 I = 0; I + 2 < Indices.Num(); I += 3)
	{
		const auto At = [&](int32 K) {
			return FVector(Lod.VertexBuffers.PositionVertexBuffer.VertexPosition(Indices[K]));
		};
		const FVector Face = -FVector::CrossProduct(At(I + 1) - At(I), At(I + 2) - At(I)).GetSafeNormal();
		for (int32 K = I; K < I + 3; ++K)
		{
			const FVector4f Normal = Lod.VertexBuffers.StaticMeshVertexBuffer.VertexTangentZ(Indices[K]);
			Wrong += FVector::DotProduct(Face, FVector(Normal.X, Normal.Y, Normal.Z)) < 0.99 ? 1 : 0;
		}
	}
	TestEqual(TEXT("corners without their face's normal"), Wrong, 0);
	TestEqual(TEXT("fiducial"), Loaded.Fiducials.Num(), 1);
	return true;
}

/**
 * Path A on a package GLB (Q-121 1). UE 5.8 registers no Datasmith translator
 * for glTF, so the load is expected to be refused, with the reason.
 */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizDatasmithLoaderTest, "ArchViz.DatasmithLoader", SpikeFlags)

bool FArchVizDatasmithLoaderTest::RunTest(const FString&)
{
	FTestWorld Test;
	const FString Dir = FPaths::ProjectSavedDir() / TEXT("ArchVizDatasmithTest");
	ArchViz::FLoadResult Loaded;
	FString Error;
	if (!TestTrue(TEXT("writes"), WritePackage(Dir)))
	{
		return false;
	}
	TestFalse(TEXT("refused"), ArchViz::MakeDatasmithLoader()->Load(Dir, *Test.Owner, Loaded, Error));
	TestTrue(*FString::Printf(TEXT("says why: %s"), *Error), Error.Contains(TEXT("not supported")));
	return true;
}

#endif
