// SPDX-License-Identifier: MIT
// Glass and the opening materials (T-557; spec 10.1, 12.4): a Proxy glass
// material shows its declared values, and its sections are translucent, cast
// no shadow and have no collision.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "ArchVizModel.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "Materials/MaterialInterface.h"
#include "StaticMeshResources.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	/** A square of glTF with two materials, `frame` and `glass`, one primitive each. */
	TArray<uint8> PaneGlb()
	{
		const float Positions[] = { -0.5f, 0, 0, 0.5f, 0, 0, 0.5f, 1, 0, -0.5f, 1, 0 };
		const float Normals[] = { 0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1 };
		const float Uvs[] = { 0, 1, 1, 1, 1, 0, 0, 0 };
		const uint32 Indices[] = { 0, 1, 2, 0, 2, 3 };
		TArray<uint8> Bin;
		Bin.Append(reinterpret_cast<const uint8*>(Positions), sizeof(Positions));
		Bin.Append(reinterpret_cast<const uint8*>(Normals), sizeof(Normals));
		Bin.Append(reinterpret_cast<const uint8*>(Uvs), sizeof(Uvs));
		Bin.Append(reinterpret_cast<const uint8*>(Indices), sizeof(Indices));
		const auto Primitive = [](int32 Material) {
			return FString::Printf(
				TEXT("{\"attributes\":{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2},\"indices\":3,\"material\":%d}"),
				Material);
		};
		const auto Named = [](const TCHAR* Name) {
			return FString::Printf(TEXT("{\"name\":\"%s\",\"pbrMetallicRoughness\":{\"baseColorFactor\":[1,0,0,1],")
									   TEXT("\"metallicFactor\":0,\"roughnessFactor\":1}}"),
				Name);
		};
		const FString Json = FString::Printf(
			TEXT("{\"asset\":{\"version\":\"2.0\"},\"scene\":0,\"scenes\":[{\"nodes\":[0]}],\"nodes\":[{\"mesh\":0}],")
			TEXT("\"meshes\":[{\"primitives\":[%s,%s]}],\"materials\":[%s,%s],")
			TEXT("\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"},")
			TEXT("{\"bufferView\":1,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"},")
			TEXT("{\"bufferView\":2,\"componentType\":5126,\"count\":4,\"type\":\"VEC2\"},")
			TEXT("{\"bufferView\":3,\"componentType\":5125,\"count\":6,\"type\":\"SCALAR\"}],")
			TEXT("\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":48},")
			TEXT("{\"buffer\":0,\"byteOffset\":48,\"byteLength\":48},{\"buffer\":0,\"byteOffset\":96,\"byteLength\":32},")
			TEXT("{\"buffer\":0,\"byteOffset\":128,\"byteLength\":24}],\"buffers\":[{\"byteLength\":152}]}"),
			*Primitive(0), *Primitive(1), *Named(TEXT("frame")), *Named(TEXT("glass")));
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

	/** A window element drawn from the pane file, its slots naming a white frame and clear glass. */
	FString WindowScene()
	{
		return TEXT(
			"{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},"
			"\"project\":{\"id\":\"p\",\"name\":\"Test\"},\"fiducials\":[],"
			"\"elements\":[{\"id\":\"w\",\"kind\":\"window\",\"mesh\":\"assets/pane.glb\",\"translation\":[0,0,0],"
			"\"rotation\":0,\"collision\":[],\"material_slots\":{\"frame\":\"white\",\"glass\":\"clear\"}}],"
			"\"materials\":["
			"{\"id\":\"white\",\"name\":\"White\",\"fidelity\":\"proxy\",\"base_color\":[240,240,236],"
			"\"roughness\":400,\"metallic\":0},"
			"{\"id\":\"clear\",\"name\":\"Clear glass\",\"fidelity\":\"proxy\",\"base_color\":[235,245,245],"
			"\"roughness\":20,\"metallic\":0,"
			"\"transparency\":{\"opacity\":20,\"tint\":[235,245,245],\"roughness\":20}}]}");
	}

	float Number(const UMaterialInstanceDynamic& Material, const TCHAR* Name)
	{
		float Value = -1;
		Material.GetScalarParameterValue(FName(Name), Value);
		return Value;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizGlassValuesTest, "ArchViz.GlassValues", InteractionFlags)

bool FArchVizGlassValuesTest::RunTest(const FString&)
{
	ArchViz::FScene Scene;
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("parses: %s"), *Error), ArchViz::ParseScene(WindowScene(), Scene, Error)) ||
		!TestEqual(TEXT("two materials"), Scene.Materials.Num(), 2))
	{
		return false;
	}
	TestFalse(TEXT("the frame is opaque"), Scene.Materials[0].bTransparent);
	const ArchViz::FMaterial& Glass = Scene.Materials[1];
	TestTrue(TEXT("the glass is transparent"), Glass.bTransparent);
	TestEqual(TEXT("opacity"), Glass.Opacity, 0.02f, 1e-6f);
	TestEqual(TEXT("tint"), Glass.Tint, FColor(235, 245, 245));
	TestEqual(TEXT("roughness"), Glass.GlassRoughness, 0.02f, 1e-6f);

	const FString Bad = WindowScene().Replace(TEXT("\"opacity\":20"), TEXT("\"opacity\":1001"));
	TestFalse(TEXT("an opacity over 1000 is refused"), ArchViz::ParseScene(Bad, Scene, Error));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizGlassSectionsTest, "ArchViz.GlassSections", InteractionFlags)

bool FArchVizGlassSectionsTest::RunTest(const FString&)
{
	IFileManager::Get().DeleteDirectory(*PackageDir(), false, true);
	if (!TestTrue(TEXT("package"),
			WriteScene(WindowScene()) &&
				FFileHelper::SaveArrayToFile(PaneGlb(), *(PackageDir() / TEXT("assets/pane.glb"))) &&
				ArchViz::Tests::Seal(PackageDir())))
	{
		return false;
	}
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!Open(*this, *Viewer))
	{
		return false;
	}
	UStaticMeshComponent* Window = Cast<UStaticMeshComponent>(Viewer->Loaded().Elements.FindRef(TEXT("w")));
	if (!TestNotNull(TEXT("the window"), Window))
	{
		return false;
	}
	UMaterialInstanceDynamic* Frame = Cast<UMaterialInstanceDynamic>(Window->GetMaterial(0));
	UMaterialInstanceDynamic* Glass = Cast<UMaterialInstanceDynamic>(Window->GetMaterial(1));
	if (!TestNotNull(TEXT("frame material"), Frame) || !TestNotNull(TEXT("glass material"), Glass))
	{
		return false;
	}

	// The frame: its scene material's values, not the model file's red.
	FLinearColor Color;
	Frame->GetVectorParameterValue(FName(TEXT("Color")), Color);
	TestTrue(TEXT("frame color"), Color.Equals(FLinearColor::FromSRGBColor(FColor(240, 240, 236)), 1e-4f));
	TestEqual(TEXT("frame roughness"), Number(*Frame, TEXT("Roughness")), 0.4f, 1e-4f);
	TestFalse(TEXT("the frame is opaque"), IsTranslucentBlendMode(Frame->GetBlendMode()));

	// The glass: translucent, with its declared values and the fixed index.
	TestTrue(TEXT("translucent"), IsTranslucentBlendMode(Glass->GetBlendMode()));
	FLinearColor Tint;
	Glass->GetVectorParameterValue(FName(TEXT("Tint")), Tint);
	TestTrue(TEXT("tint"), Tint.Equals(FLinearColor::FromSRGBColor(FColor(235, 245, 245)), 1e-4f));
	TestEqual(TEXT("roughness"), Number(*Glass, TEXT("Roughness")), 0.02f, 1e-6f);
	TestEqual(TEXT("opacity"), Number(*Glass, TEXT("Opacity")), 0.02f, 1e-6f);
	TestEqual(TEXT("index of refraction"), Number(*Glass, TEXT("Ior")), 1.52f, 1e-6f);

	const FStaticMeshRenderData* Data = Window->GetStaticMesh()->GetRenderData();
	if (!TestNotNull(TEXT("render data"), Data) ||
		!TestEqual(TEXT("two sections"), Data->LODResources[0].Sections.Num(), 2))
	{
		return false;
	}
	TestTrue(TEXT("the frame casts a shadow"), Data->LODResources[0].Sections[0].bCastShadow);
	TestFalse(TEXT("the glass casts none"), Data->LODResources[0].Sections[1].bCastShadow);
	TestTrue(TEXT("no collision"), Window->GetCollisionEnabled() == ECollisionEnabled::NoCollision);
	TestEqual(TEXT("no collision solid for the window"), Viewer->Loaded().Solids.Num(), 0);
	return true;
}

#endif
