// SPDX-License-Identifier: MIT
// Imported models (T-517): the stored form of T-516 read as it is: sections
// per material, normals, texture coordinates and textures, placed by
// translation and quarter turns, shared between occurrences of one file,
// swapped by a model variant slot (spec 12.1, 12.3, 12.4).

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizSeal.h"
#include "ArchVizModel.h"
#include "ArchVizQuadGlb.h"
#include "ArchVizViewer.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/Engine.h"
#include "Engine/StaticMesh.h"
#include "Engine/Texture2D.h"
#include "Engine/World.h"
#include "GameFramework/WorldSettings.h"
#include "HAL/FileManager.h"
#include "HAL/PlatformMemory.h"
#include "HAL/PlatformTime.h"
#include "Interfaces/IPluginManager.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/AutomationTest.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "StaticMeshResources.h"

namespace ArchViz::Tests
{
	/**
	 * A glTF quad `Width` by `Height` meters standing on its bottom edge, one
	 * material, red or showing the image file `Skin` beside it.
	 */
	TArray<uint8> QuadGlb(
		float Width, float Height, const TCHAR* Skin, const TCHAR* Name, const TCHAR* Finish)
	{
		const float Positions[] = { -Width / 2, 0, 0, Width / 2, 0, 0, Width / 2, Height, 0, -Width / 2, Height, 0 };
		const float Normals[] = { 0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1 };
		const float Uvs[] = { 0, 1, 1, 1, 1, 0, 0, 0 };
		const uint32 Indices[] = { 0, 1, 2, 0, 2, 3 };
		TArray<uint8> Bin;
		for (const auto& Part : { TConstArrayView<uint8>(reinterpret_cast<const uint8*>(Positions), sizeof(Positions)),
				 TConstArrayView<uint8>(reinterpret_cast<const uint8*>(Normals), sizeof(Normals)),
				 TConstArrayView<uint8>(reinterpret_cast<const uint8*>(Uvs), sizeof(Uvs)),
				 TConstArrayView<uint8>(reinterpret_cast<const uint8*>(Indices), sizeof(Indices)) })
		{
			Bin.Append(Part.GetData(), Part.Num());
		}
		const FString Texture = Skin ? FString(TEXT("\"baseColorTexture\":{\"index\":0},")) : FString();
		const FString Images = Skin
			? FString::Printf(TEXT("\"textures\":[{\"source\":0}],\"images\":[{\"uri\":\"%s\"}],"), Skin)
			: FString();
		const FString Json = FString::Printf(
			TEXT("{\"asset\":{\"version\":\"2.0\"},\"scene\":0,\"scenes\":[{\"nodes\":[0]}],\"nodes\":[{\"mesh\":0}],")
			TEXT("\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2},")
			TEXT("\"indices\":3,\"material\":0}]}],")
			TEXT("%s\"materials\":[{\"name\":\"%s\",%s\"pbrMetallicRoughness\":{%s\"baseColorFactor\":[1,0,0,1],")
			TEXT("\"metallicFactor\":0,")
			TEXT("\"roughnessFactor\":1}}],")
			TEXT("\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"},")
			TEXT("{\"bufferView\":1,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"},")
			TEXT("{\"bufferView\":2,\"componentType\":5126,\"count\":4,\"type\":\"VEC2\"},")
			TEXT("{\"bufferView\":3,\"componentType\":5125,\"count\":6,\"type\":\"SCALAR\"}],")
			TEXT("\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":48},")
			TEXT("{\"buffer\":0,\"byteOffset\":48,\"byteLength\":48},{\"buffer\":0,\"byteOffset\":96,\"byteLength\":32},")
			TEXT("{\"buffer\":0,\"byteOffset\":128,\"byteLength\":24}],\"buffers\":[{\"byteLength\":152}]}"),
			*Images, Name, Finish, *Texture);
		FTCHARToUTF8 Text(*Json);
		TArray<uint8> Chunk(reinterpret_cast<const uint8*>(Text.Get()), Text.Length());
		while (Chunk.Num() % 4)
		{
			Chunk.Add(' ');
		}
		TArray<uint8> Out;
		const auto U32 = [&Out](uint32 V) { Out.Append(reinterpret_cast<const uint8*>(&V), 4); };
		U32(0x46546C67);
		U32(2);
		U32(12 + 8 + Chunk.Num() + 8 + Bin.Num());
		U32(Chunk.Num());
		U32(0x4E4F534A);
		Out.Append(Chunk);
		U32(Bin.Num());
		U32(0x004E4942);
		Out.Append(Bin);
		return Out;
	}
}

namespace
{
	constexpr EAutomationTestFlags ModelFlags =
		EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter;

	/** The declared size of the bench of fixtures/models/bench-package: 48 x 24 x 36 in, in cm. */
	const FVector BenchSize(121.92, 60.96, 91.44);

	using ArchViz::Tests::QuadGlb;

	/** T-516's 2% tolerance (spec 10.2) on each side. */
	bool Near(const FVector& Got, const FVector& Want)
	{
		return FMath::Abs(Got.X - Want.X) <= Want.X * 0.02 && FMath::Abs(Got.Y - Want.Y) <= Want.Y * 0.02 &&
			FMath::Abs(Got.Z - Want.Z) <= Want.Z * 0.02;
	}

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
			World->GetWorldSettings()->NotifyBeginPlay();
		}

		~FPlayWorld()
		{
			GEngine->DestroyWorldContext(World);
			World->DestroyWorld(false);
		}
	};

	/** The committed package of two benches: `-ArchVizBench=`, else beside the plugin in the repository. */
	FString BenchDir()
	{
		FString Given;
		if (FParse::Value(FCommandLine::Get(), TEXT("ArchVizBench="), Given))
		{
			return Given;
		}
		const TSharedPtr<IPlugin> Plugin = IPluginManager::Get().FindPlugin(TEXT("ArchVizBridge"));
		const FString Base = Plugin ? Plugin->GetBaseDir() : FString();
		// The plugin is linked into the host project, two folders deeper.
		for (const TCHAR* Up : { TEXT("../../fixtures"), TEXT("../../../../fixtures") })
		{
			FString Dir = FPaths::ConvertRelativePathToFull(Base / Up / TEXT("models/bench-package"));
			FPaths::CollapseRelativeDirectories(Dir);
			if (IFileManager::Get().FileExists(*(Dir / TEXT("scene.json"))))
			{
				return Dir;
			}
		}
		return FString();
	}

	/** The one model file of the bench package, by its path in the package. */
	FString BenchModel(const FString& Dir)
	{
		TArray<FString> Files;
		IFileManager::Get().FindFiles(Files, *(Dir / TEXT("assets/*.glb")), true, false);
		return Files.Num() == 1 ? FString(TEXT("assets")) / Files[0] : FString();
	}

	UStaticMeshComponent* MeshOf(const AArchVizViewer& Viewer, const TCHAR* Label)
	{
		for (const ArchViz::FElement& Element : Viewer.Loaded().Scene.Elements)
		{
			if (Element.Label == Label)
			{
				return Cast<UStaticMeshComponent>(Viewer.Loaded().Elements.FindRef(Element.Id));
			}
		}
		return nullptr;
	}

	FVector Extent(const UStaticMeshComponent& Component)
	{
		return Component.Bounds.BoxExtent * 2;
	}

	FString VariantDir()
	{
		return FPaths::ProjectSavedDir() / TEXT("ArchVizModelTest");
	}

	/** One model element with a model slot of two files, `a` (1 x 2 m) and `b` (3 x 0.5 m). */
	bool WriteVariantPackage()
	{
		IFileManager::Get().DeleteDirectory(*VariantDir(), false, true);
		const FString Scene = TEXT(
			"{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},"
			"\"project\":{\"id\":\"p\",\"name\":\"Test\"},\"fiducials\":[],"
			"\"elements\":[{\"id\":\"e1\",\"kind\":\"occurrence\",\"label\":\"EQ-001\",\"mesh\":\"assets/a.glb\","
			"\"translation\":[0,0,0],\"rotation\":0,\"occurrence\":{\"element_type\":\"t\"}}],"
			"\"variant_slots\":[{\"id\":\"s1\",\"owner\":\"t\",\"kind\":\"model\",\"options\":[\"a\",\"b\"],"
			"\"selected\":\"a\",\"models\":{\"a\":\"assets/a.glb\",\"b\":\"assets/b.glb\"}}]}");
		return FFileHelper::SaveStringToFile(Scene, *(VariantDir() / TEXT("scene.json")),
				   FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) &&
			FFileHelper::SaveArrayToFile(QuadGlb(1, 2), *(VariantDir() / TEXT("assets/a.glb"))) &&
			FFileHelper::SaveArrayToFile(QuadGlb(3, 0.5f), *(VariantDir() / TEXT("assets/b.glb"))) &&
			ArchViz::Tests::Seal(VariantDir());
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizModelReadTest, "ArchViz.ModelRead", ModelFlags)

bool FArchVizModelReadTest::RunTest(const FString&)
{
	const FString Dir = BenchDir();
	if (!TestFalse(TEXT("the bench package is found; run `cargo test -p archviz-converters`"), Dir.IsEmpty()))
	{
		return false;
	}
	TArray<uint8> Bytes;
	if (!TestTrue(TEXT("model file"), FFileHelper::LoadFileToArray(Bytes, *(Dir / BenchModel(Dir)))))
	{
		return false;
	}
	ArchViz::FModel Model;
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("reads: %s"), *Error), ArchViz::ReadModelGlb(Bytes, Model, Error)))
	{
		return false;
	}
	TestEqual(TEXT("one section per material"), Model.Sections.Num(), 2);
	TestEqual(TEXT("two materials"), Model.Materials.Num(), 2);
	for (const ArchViz::FModelSection& Section : Model.Sections)
	{
		TestTrue(TEXT("triangles"), Section.Indices.Num() > 0 && Section.Indices.Num() % 3 == 0);
		TestEqual(TEXT("a normal per vertex"), Section.Normals.Num(), Section.Positions.Num());
		TestEqual(TEXT("a texture coordinate per vertex"), Section.Uvs.Num(), Section.Positions.Num());
		for (const FVector& Normal : Section.Normals)
		{
			if (!FMath::IsNearlyEqual(Normal.Size(), 1.0, 1e-3))
			{
				AddError(TEXT("a normal is not a unit vector"));
				break;
			}
		}
	}
	// Oak has the checker and the packed map, steel only its factors.
	int32 Textured = 0;
	for (const ArchViz::FModelMaterial& Material : Model.Materials)
	{
		if (!Material.BaseColorFile.IsEmpty())
		{
			++Textured;
			TestFalse(TEXT("the packed map"), Material.MetallicRoughnessFile.IsEmpty());
			TestTrue(TEXT("beside the model"), Material.BaseColorFile.StartsWith(TEXT("textures/")));
		}
	}
	TestEqual(TEXT("one textured material"), Textured, 1);
	// UE centimeters: x width, y depth, z height, the base on the floor.
	TestTrue(*FString::Printf(TEXT("declared size, got %s"), *Model.Bounds.GetSize().ToString()),
		Near(Model.Bounds.GetSize(), BenchSize));
	TestTrue(TEXT("on the floor"), FMath::Abs(Model.Bounds.Min.Z) < 0.01);
	TestTrue(TEXT("centered"), FMath::Abs(Model.Bounds.GetCenter().X) < 0.01 && FMath::Abs(Model.Bounds.GetCenter().Y) < 0.01);

	TArray<uint8> Bad = Bytes;
	Bad.SetNum(Bad.Num() / 2);
	TestFalse(TEXT("a cut file is an error"), ArchViz::ReadModelGlb(Bad, Model, Error));
	TestFalse(TEXT("not a panic"), Error.IsEmpty());
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizModelLoadTest, "ArchViz.ModelLoad", ModelFlags)

bool FArchVizModelLoadTest::RunTest(const FString&)
{
	const FString Dir = BenchDir();
	if (!TestFalse(TEXT("the bench package is found; run `cargo test -p archviz-converters`"), Dir.IsEmpty()))
	{
		return false;
	}
	FPlayWorld Play;
	AArchVizViewer* Viewer = Play.World->SpawnActor<AArchVizViewer>();
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(Dir, Error)))
	{
		return false;
	}
	UStaticMeshComponent* First = MeshOf(*Viewer, TEXT("EQ-001"));
	UStaticMeshComponent* Second = MeshOf(*Viewer, TEXT("EQ-002"));
	if (!TestTrue(TEXT("both benches are static meshes"), First && Second && First->GetStaticMesh()))
	{
		return false;
	}

	// The sections, normals and texture coordinates of the file.
	UStaticMesh* Mesh = First->GetStaticMesh();
	TestEqual(TEXT("two sections"), Mesh->GetNumSections(0), 2);
	TestEqual(TEXT("two material slots"), First->GetNumMaterials(), 2);
	// Texture streaming asks each slot for its UV density, and a build without it stops on an ensure.
	for (const FStaticMaterial& Slot : Mesh->GetStaticMaterials())
	{
		TestTrue(TEXT("UV density is set"), Slot.UVChannelData.bInitialized);
	}
	const FStaticMeshLODResources& Lod = Mesh->GetRenderData()->LODResources[0];
	const FStaticMeshVertexBuffer& Vertices = Lod.VertexBuffers.StaticMeshVertexBuffer;
	TestTrue(TEXT("vertices"), Vertices.GetNumVertices() > 0);
	bool bNormals = true, bUvsVary = false;
	for (uint32 I = 0; I < Vertices.GetNumVertices(); ++I)
	{
		bNormals &= FMath::IsNearlyEqual(FVector(Vertices.VertexTangentZ(I)).Size(), 1.0, 0.02);
		bUvsVary |= Vertices.GetVertexUV(I, 0) != Vertices.GetVertexUV(0, 0);
	}
	TestTrue(TEXT("unit normals"), bNormals);
	TestTrue(TEXT("texture coordinates"), bUvsVary);

	// Front faces look outward: UE's have the right-hand normal pointing inward.
	TArray<uint32> Indices;
	Lod.IndexBuffer.GetCopy(Indices);
	int32 Inward = 0, Triangles = 0;
	for (int32 I = 0; I + 2 < Indices.Num(); I += 3)
	{
		const auto Corner = [&](int32 K) { return FVector(Lod.VertexBuffers.PositionVertexBuffer.VertexPosition(Indices[I + K])); };
		const FVector Face = -FVector::CrossProduct(Corner(1) - Corner(0), Corner(2) - Corner(0));
		const FVector Normal = FVector(Vertices.VertexTangentZ(Indices[I])) + FVector(Vertices.VertexTangentZ(Indices[I + 1])) +
			FVector(Vertices.VertexTangentZ(Indices[I + 2]));
		if (Face.SizeSquared() > 1e-6)
		{
			++Triangles;
			Inward += FVector::DotProduct(Face, Normal) > 0 ? 0 : 1;
		}
	}
	TestTrue(TEXT("triangles"), Triangles > 0);
	TestEqual(TEXT("front faces agree with the normals"), Inward, 0);

	// Looking down onto the first bench finds it, not the second.
	FString Hit = Viewer->ElementAt(FVector(0, 0, 300), FVector(0, 0, -10));
	const ArchViz::FElement* Named = Viewer->Loaded().Scene.Elements.FindByPredicate(
		[](const ArchViz::FElement& E) { return E.Label == TEXT("EQ-001"); });
	TestTrue(TEXT("look-at finds the model"), Named && Hit == Named->Id);
	TestEqual(TEXT("and nothing beside it"), Viewer->ElementAt(FVector(500, 0, 300), FVector(500, 0, -10)), FString());

	// The textures: the oak section has the checker and the packed map.
	int32 Textured = 0;
	for (int32 I = 0; I < First->GetNumMaterials(); ++I)
	{
		UMaterialInstanceDynamic* Material = Cast<UMaterialInstanceDynamic>(First->GetMaterial(I));
		if (!TestNotNull(TEXT("an instance of the master material"), Material))
		{
			return false;
		}
		UTexture* Base = nullptr;
		float UseMeshUv = 0, UseBase = 0;
		Material->GetScalarParameterValue(FName(TEXT("UseMeshUV")), UseMeshUv);
		Material->GetScalarParameterValue(FName(TEXT("UseBaseColorMap")), UseBase);
		TestEqual(TEXT("a model's own texture coordinates"), UseMeshUv, 1.0f);
		if (Material->GetTextureParameterValue(FName(TEXT("BaseColorTexture")), Base) && UseBase > 0.5f)
		{
			++Textured;
			TestTrue(TEXT("a real image"), Cast<UTexture2D>(Base) && Cast<UTexture2D>(Base)->GetSizeX() > 1);
			float UsePacked = 0;
			Material->GetScalarParameterValue(FName(TEXT("UseMetallicRoughnessMap")), UsePacked);
			TestEqual(TEXT("the packed map"), UsePacked, 1.0f);
		}
	}
	TestEqual(TEXT("one section is textured"), Textured, 1);

	// Size, place and turn: the second bench is turned a quarter turn and 100 in east.
	TestTrue(*FString::Printf(TEXT("declared size, got %s"), *Extent(*First).ToString()),
		Near(Extent(*First), BenchSize));
	TestTrue(*FString::Printf(TEXT("turned, got %s"), *Extent(*Second).ToString()),
		Near(Extent(*Second), FVector(BenchSize.Y, BenchSize.X, BenchSize.Z)));
	TestTrue(TEXT("placed"), First->GetComponentLocation().Equals(FVector::ZeroVector, 0.01));
	TestTrue(TEXT("100 in east"), Second->GetComponentLocation().Equals(FVector(254, 0, 0), 0.01));

	// Two occurrences of one file share its mesh data.
	TestTrue(TEXT("one static mesh"), Second->GetStaticMesh() == Mesh);
	TestTrue(TEXT("and its materials"), Second->GetMaterial(0) == First->GetMaterial(0));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizModelVariantTest, "ArchViz.ModelVariant", ModelFlags)

bool FArchVizModelVariantTest::RunTest(const FString&)
{
	if (!TestTrue(TEXT("package"), WriteVariantPackage()))
	{
		return false;
	}
	FPlayWorld Play;
	AArchVizViewer* Viewer = Play.World->SpawnActor<AArchVizViewer>();
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(VariantDir(), Error)))
	{
		return false;
	}
	UStaticMeshComponent* Mesh = MeshOf(*Viewer, TEXT("EQ-001"));
	if (!TestNotNull(TEXT("a static mesh"), Mesh))
	{
		return false;
	}
	TestTrue(*FString::Printf(TEXT("a, got %s"), *Extent(*Mesh).ToString()),
		Extent(*Mesh).Equals(FVector(100, 0, 200), 1.0));

	const auto Selections = [] {
		FString Out;
		FFileHelper::LoadFileToString(Out, *(VariantDir() / TEXT("selections.json")));
		return Out;
	};
	FString Status;
	TestTrue(TEXT("cycles"), Viewer->Cycle(TEXT("s1"), Status));
	TestEqual(TEXT("selections.json"), Selections(),
		FString(TEXT("{\"schema_version\":1,\"project\":\"p\",\"selections\":[{\"slot\":\"s1\",\"selected\":\"b\",\"document\":\"a\"}]}")));
	TestTrue(*FString::Printf(TEXT("swapped to b, got %s"), *Extent(*MeshOf(*Viewer, TEXT("EQ-001"))).ToString()),
		Extent(*MeshOf(*Viewer, TEXT("EQ-001"))).Equals(FVector(300, 0, 50), 1.0));

	TestTrue(TEXT("cycles back"), Viewer->Cycle(TEXT("s1"), Status));
	TestEqual(TEXT("selections.json again"), Selections(),
		FString(TEXT("{\"schema_version\":1,\"project\":\"p\",\"selections\":[{\"slot\":\"s1\",\"selected\":\"a\",\"document\":\"a\"}]}")));
	TestTrue(TEXT("a again"), Extent(*MeshOf(*Viewer, TEXT("EQ-001"))).Equals(FVector(100, 0, 200), 1.0));

	// A file the package lacks is an error that names it, not a crash.
	// The manifest is written again without it: a file whose line is unchanged
	// is not read again (T-669).
	IFileManager::Get().Delete(*(VariantDir() / TEXT("assets/b.glb")));
	TestTrue(TEXT("written"), ArchViz::Tests::Seal(VariantDir()));
	TestFalse(TEXT("a missing model file fails the load"), Viewer->Reload(Error));
	TestTrue(*Error, Error.Contains(TEXT("assets/b.glb")));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizModelBudgetTest, "ArchViz.ModelBudget", ModelFlags)

/**
 * 50 placements of a 100,000-triangle model: `-ArchVizBudget=<folder>` names
 * the package of `cargo test -p archviz-xtask -- --ignored model_budget`.
 * Without it the test passes having measured nothing. Load time and memory
 * go to the log; frame time needs the packaged build (docs/DECISIONS.md).
 */
bool FArchVizModelBudgetTest::RunTest(const FString&)
{
	FString Dir;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizBudget="), Dir))
	{
		return true;
	}
	FPlayWorld Play;
	AArchVizViewer* Viewer = Play.World->SpawnActor<AArchVizViewer>();
	const uint64 Before = FPlatformMemory::GetStats().UsedPhysical;
	const double Start = FPlatformTime::Seconds();
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(Dir, Error)))
	{
		return false;
	}
	const double Ms = (FPlatformTime::Seconds() - Start) * 1000;
	const double Mb = (FPlatformMemory::GetStats().UsedPhysical - Before) / (1024.0 * 1024.0);
	UStaticMesh* Mesh = nullptr;
	int32 Placed = 0, Triangles = 0;
	for (const TPair<FString, USceneComponent*>& Pair : Viewer->Loaded().Elements)
	{
		const UStaticMeshComponent* Component = Cast<UStaticMeshComponent>(Pair.Value);
		if (Component && !Mesh)
		{
			Mesh = Component->GetStaticMesh();
		}
		Placed += Component && Component->GetStaticMesh() == Mesh;
	}
	if (Mesh)
	{
		Triangles = Mesh->GetRenderData()->LODResources[0].GetNumTriangles();
	}
	TestEqual(TEXT("50 placements share one mesh"), Placed, 50);
	TestEqual(TEXT("of 100,352 triangles"), Triangles, 100352);
	UE_LOG(LogTemp, Display, TEXT("ArchVizModelBudget: load %.0f ms, memory +%.0f MB, %d placements, %d triangles each"),
		Ms, Mb, Placed, Triangles);
	return true;
}

#endif
