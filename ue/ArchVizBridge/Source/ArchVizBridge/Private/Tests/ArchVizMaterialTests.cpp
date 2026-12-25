// SPDX-License-Identifier: MIT
// Textured materials (T-513): the package's texture files feed the
// world-aligned master material with the tile size of scene.json (spec 12.4),
// Proxy fallbacks and Generated materials reach the Proposed list, and a
// material slot cycles textured options (spec 12.3).

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizSeal.h"
#include "ArchVizPawn.h"
#include "ArchVizRuntime.h"
#include "ArchVizViewer.h"
#include "Engine/Engine.h"
#include "Engine/Texture2D.h"
#include "Engine/World.h"
#include "GameFramework/WorldSettings.h"
#include "HAL/FileManager.h"
#include "IImageWrapper.h"
#include "IImageWrapperModule.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/SecureHash.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"

namespace ArchViz::Tests
{
	// Defined in ArchVizBridgeTests.cpp.
	TArray<uint8> TetrahedronGlb();
}

namespace
{
	constexpr EAutomationTestFlags MaterialFlags =
		EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter;

	/** 24 in and 12 in, in nanometers. */
	constexpr const TCHAR* TwoFeet = TEXT("609600000");
	constexpr const TCHAR* OneFoot = TEXT("304800000");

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

	FString PackageDir()
	{
		return FPaths::ProjectSavedDir() / TEXT("ArchVizMaterialTest");
	}

	/** An 8 by 8 PNG, gray or color, of a value that tells files apart. */
	TArray<uint8> Png(bool bGray, uint8 Value)
	{
		constexpr int32 Side = 8;
		TArray<uint8> Raw;
		for (int32 I = 0; I < Side * Side; ++I)
		{
			if (bGray)
			{
				Raw.Add(Value);
			}
			else
			{
				// BGRA
				Raw.Append({ Value, static_cast<uint8>(I), 0, 255 });
			}
		}
		IImageWrapperModule& Module = FModuleManager::LoadModuleChecked<IImageWrapperModule>(TEXT("ImageWrapper"));
		const TSharedPtr<IImageWrapper> Wrapper = Module.CreateImageWrapper(EImageFormat::PNG);
		Wrapper->SetRaw(Raw.GetData(), Raw.Num(), Side, Side, bGray ? ERGBFormat::Gray : ERGBFormat::BGRA, 8);
		const TArray64<uint8>& Compressed = Wrapper->GetCompressed();
		return TArray<uint8>(Compressed.GetData(), static_cast<int32>(Compressed.Num()));
	}

	bool Put(const TCHAR* Name, const TArray<uint8>& Bytes)
	{
		return FFileHelper::SaveArrayToFile(Bytes, *(PackageDir() / Name));
	}

	/** The files every test of this unit uses, under the package folder. */
	bool WriteTextures()
	{
		return Put(TEXT("assets/textures/a_base.png"), Png(false, 10)) &&
			Put(TEXT("assets/textures/a_normal.png"), Png(false, 20)) &&
			Put(TEXT("assets/textures/a_rough.png"), Png(true, 30)) &&
			Put(TEXT("assets/textures/b_base.png"), Png(false, 40)) &&
			Put(TEXT("assets/textures/bad.png"), TArray<uint8>({ 'n', 'o', 'p', 'e' }));
	}

	FString MaterialRow(const TCHAR* Id, const TCHAR* Name, const TCHAR* Fidelity, const TCHAR* Tile, const TCHAR* Textures)
	{
		return FString::Printf(
			TEXT("{\"id\":\"%s\",\"name\":\"%s\",\"fidelity\":\"%s\",\"base_color\":[200,100,50],")
			TEXT("\"roughness\":700,\"metallic\":100,\"tile_size\":%s%s}"),
			Id, Name, Fidelity, Tile, Textures);
	}

	FString Tile(const TCHAR* Width, const TCHAR* Height)
	{
		return FString::Printf(TEXT("{\"width\":%s,\"height\":%s}"), Width, Height);
	}

	const TCHAR* TexturesA()
	{
		return TEXT(",\"textures\":{\"base_color\":\"assets/textures/a_base.png\",")
			TEXT("\"normal\":\"assets/textures/a_normal.png\",\"roughness\":\"assets/textures/a_rough.png\"}");
	}

	/**
	 * One wall with a material slot s1 whose options are `Options`, selected
	 * `Selected`; `Materials` is the scene's materials array body.
	 */
	FString Scene(const FString& Materials, const TCHAR* Options, const TCHAR* Selected, const TCHAR* Extra = TEXT(""))
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"Test\"},\"fiducials\":[],")
			TEXT("\"elements\":[{\"id\":\"wall\",\"kind\":\"wall\",\"label\":\"W-001\",\"mesh\":\"assets/e1.glb\",")
			TEXT("\"translation\":[0,0,0],\"material_slots\":{\"left\":\"%s\"}}],")
			TEXT("\"variant_slots\":[{\"id\":\"s1\",\"owner\":\"wall\",\"kind\":\"material\",\"options\":[%s],")
			TEXT("\"selected\":\"%s\"}],\"materials\":[%s]%s}"),
			Selected, Options, Selected, *Materials, Extra);
	}

	bool WritePackage(const FString& Json)
	{
		IFileManager::Get().DeleteDirectory(*PackageDir(), false, true);
		return WriteTextures() &&
			FFileHelper::SaveStringToFile(Json, *(PackageDir() / TEXT("scene.json")),
				FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) &&
			Put(TEXT("assets/e1.glb"), ArchViz::Tests::TetrahedronGlb()) &&
			ArchViz::Tests::Seal(PackageDir());
	}

	FString Selections()
	{
		FString Out;
		FFileHelper::LoadFileToString(Out, *(PackageDir() / TEXT("selections.json")));
		return Out;
	}

	FString Selected(const TCHAR* Option)
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"project\":\"p\",\"selections\":[{\"slot\":\"s1\",\"selected\":\"%s\",\"document\":\"m1\"}]}"),
			Option);
	}

	UMaterialInstanceDynamic* Shown(const AArchVizViewer& Viewer)
	{
		UPrimitiveComponent* Mesh = Cast<UPrimitiveComponent>(Viewer.Loaded().Elements.FindRef(TEXT("wall")));
		return Mesh ? Cast<UMaterialInstanceDynamic>(Mesh->GetMaterial(0)) : nullptr;
	}

	float Scalar(const UMaterialInstanceDynamic& Material, const TCHAR* Name)
	{
		float Value = -1;
		Material.GetScalarParameterValue(FName(Name), Value);
		return Value;
	}

	UTexture* Map(const UMaterialInstanceDynamic& Material, const TCHAR* Name)
	{
		UTexture* Value = nullptr;
		Material.GetTextureParameterValue(FName(Name), Value);
		return Value;
	}

	FLinearColor Color(const UMaterialInstanceDynamic& Material)
	{
		FLinearColor Value(-1, -1, -1);
		Material.GetVectorParameterValue(FName(TEXT("Color")), Value);
		return Value;
	}

	bool Contains(const TArray<FString>& Lines, const TCHAR* Part)
	{
		return Lines.ContainsByPredicate([&](const FString& Line) { return Line.Contains(Part); });
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizTileRepeatTest, "ArchViz.TileRepeat", MaterialFlags)

bool FArchVizTileRepeatTest::RunTest(const FString&)
{
	// A wall with a 24 in by 24 in tile: the master material divides world
	// centimeters by TileWidth and TileHeight, so one repeat spans 60.96 cm.
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.World->SpawnActor<AArchVizViewer>();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(
			MaterialRow(TEXT("m1"), TEXT("Oak"), TEXT("library"), *Tile(TwoFeet, TwoFeet), TexturesA()),
			TEXT("\"m1\""), TEXT("m1")))))
	{
		return false;
	}
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(PackageDir(), Error)))
	{
		return false;
	}

	const ArchViz::FScene& Parsed0 = Viewer->Loaded().Scene;
	if (!TestEqual(TEXT("one material"), Parsed0.Materials.Num(), 1))
	{
		return false;
	}
	const ArchViz::FMaterial& Parsed = Parsed0.Materials[0];
	TestEqual(TEXT("name"), Parsed.Name, FString(TEXT("Oak")));
	TestTrue(TEXT("has a tile"), Parsed.bHasTile);
	TestEqual(TEXT("tile width, cm"), Parsed.TileWidthCm, 60.96, 1e-9);
	TestEqual(TEXT("tile height, cm"), Parsed.TileHeightCm, 60.96, 1e-9);
	TestEqual(TEXT("the three maps"), Parsed.Textures.Num(), 3);

	UMaterialInstanceDynamic* Material = Shown(*Viewer);
	if (!TestNotNull(TEXT("the wall has a dynamic material"), Material))
	{
		return false;
	}
	TestEqual(TEXT("one repeat across 24 in: width"), Scalar(*Material, TEXT("TileWidth")), 60.96f, 1e-4f);
	TestEqual(TEXT("one repeat up 24 in: height"), Scalar(*Material, TEXT("TileHeight")), 60.96f, 1e-4f);
	TestEqual(TEXT("not the stand-in checker"), Scalar(*Material, TEXT("Checker")), 0.0f);
	TestEqual(TEXT("base color map on"), Scalar(*Material, TEXT("UseBaseColorMap")), 1.0f);
	TestEqual(TEXT("normal map on"), Scalar(*Material, TEXT("UseNormalMap")), 1.0f);
	TestEqual(TEXT("roughness map on"), Scalar(*Material, TEXT("UseRoughnessMap")), 1.0f);
	TestEqual(TEXT("metallic map off"), Scalar(*Material, TEXT("UseMetallicMap")), 0.0f);
	TestEqual(TEXT("occlusion map off"), Scalar(*Material, TEXT("UseAmbientOcclusionMap")), 0.0f);

	// Base color is sRGB, the others are data; a gray file decodes too.
	UTexture* Base = Map(*Material, TEXT("BaseColorTexture"));
	UTexture* Normal = Map(*Material, TEXT("NormalTexture"));
	UTexture* Rough = Map(*Material, TEXT("RoughnessTexture"));
	if (TestNotNull(TEXT("base color texture"), Base) && TestNotNull(TEXT("normal texture"), Normal) &&
		TestNotNull(TEXT("roughness texture"), Rough))
	{
		TestEqual(TEXT("base color width"), Base->GetSurfaceWidth(), 8.0f);
		TestEqual(TEXT("roughness height"), Rough->GetSurfaceHeight(), 8.0f);
		TestTrue(TEXT("base color is sRGB"), Base->SRGB);
		TestFalse(TEXT("normal is linear"), Normal->SRGB);
		TestFalse(TEXT("roughness is linear"), Rough->SRGB);
		TestEqual(TEXT("repeats"), static_cast<int32>(Cast<UTexture2D>(Base)->AddressX), static_cast<int32>(TA_Wrap));
	}
	TestFalse(TEXT("nothing Proposed about it"), Contains(Viewer->Loaded().Proposed, TEXT("Oak")));

	// A tile that is not square, with the width first.
	if (!TestTrue(TEXT("rewritten"), WritePackage(Scene(
			MaterialRow(TEXT("m1"), TEXT("Oak"), TEXT("library"), *Tile(OneFoot, TwoFeet), TexturesA()),
			TEXT("\"m1\""), TEXT("m1")))))
	{
		return false;
	}
	TestTrue(TEXT("reloads"), Viewer->Reload(Error));
	Material = Shown(*Viewer);
	if (TestNotNull(TEXT("material after reload"), Material))
	{
		TestEqual(TEXT("12 in wide"), Scalar(*Material, TEXT("TileWidth")), 30.48f, 1e-4f);
		TestEqual(TEXT("24 in tall"), Scalar(*Material, TEXT("TileHeight")), 60.96f, 1e-4f);
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizTextureCycleTest, "ArchViz.TextureCycle", MaterialFlags)

bool FArchVizTextureCycleTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.World->SpawnActor<AArchVizViewer>();
	const FString Materials = FString::Join(
		TArray<FString>{
			MaterialRow(TEXT("m1"), TEXT("Oak"), TEXT("library"), *Tile(TwoFeet, TwoFeet), TexturesA()),
			MaterialRow(TEXT("m2"), TEXT("Pine"), TEXT("library"), *Tile(OneFoot, TwoFeet),
				TEXT(",\"textures\":{\"base_color\":\"assets/textures/b_base.png\"}")),
			// A Proxy: values only.
			MaterialRow(TEXT("m3"), TEXT("Paint"), TEXT("proxy"), TEXT("null"), TEXT("")) },
		TEXT(","));
	if (!TestTrue(TEXT("package"), WritePackage(Scene(Materials, TEXT("\"m1\",\"m2\",\"m3\""), TEXT("m1")))))
	{
		return false;
	}
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(PackageDir(), Error)))
	{
		return false;
	}
	UMaterialInstanceDynamic* First = Shown(*Viewer);
	UTexture* FirstBase = First ? Map(*First, TEXT("BaseColorTexture")) : nullptr;
	if (!TestNotNull(TEXT("m1 shows its texture"), FirstBase))
	{
		return false;
	}
	TestEqual(TEXT("nothing written by a load"), Selections(), FString());

	FString Status;
	TestTrue(TEXT("cycles to m2"), Viewer->Cycle(TEXT("s1"), Status));
	TestEqual(TEXT("selections after m2"), Selections(), Selected(TEXT("m2")));
	UMaterialInstanceDynamic* Second = Shown(*Viewer);
	UTexture* SecondBase = Second ? Map(*Second, TEXT("BaseColorTexture")) : nullptr;
	if (TestNotNull(TEXT("m2 shows its texture"), SecondBase))
	{
		TestTrue(TEXT("a different texture"), SecondBase != FirstBase);
		TestEqual(TEXT("m2 tile width"), Scalar(*Second, TEXT("TileWidth")), 30.48f, 1e-4f);
		TestEqual(TEXT("m2 tile height"), Scalar(*Second, TEXT("TileHeight")), 60.96f, 1e-4f);
		TestEqual(TEXT("m2 has no normal map"), Scalar(*Second, TEXT("UseNormalMap")), 0.0f);
	}

	TestTrue(TEXT("cycles to m3"), Viewer->Cycle(TEXT("s1"), Status));
	TestEqual(TEXT("selections after m3"), Selections(), Selected(TEXT("m3")));
	UMaterialInstanceDynamic* Proxy = Shown(*Viewer);
	if (TestNotNull(TEXT("m3 shows"), Proxy))
	{
		// Its own Proxy values, flat: sRGB (200, 100, 50) as linear color.
		TestTrue(TEXT("proxy color"), Color(*Proxy).Equals(FLinearColor::FromSRGBColor(FColor(200, 100, 50)), 1e-4f));
		TestEqual(TEXT("proxy roughness"), Scalar(*Proxy, TEXT("Roughness")), 0.7f, 1e-4f);
		TestEqual(TEXT("proxy metallic"), Scalar(*Proxy, TEXT("Metallic")), 0.1f, 1e-4f);
		TestEqual(TEXT("proxy is flat"), Scalar(*Proxy, TEXT("Checker")), 0.0f);
		TestEqual(TEXT("proxy has no base map"), Scalar(*Proxy, TEXT("UseBaseColorMap")), 0.0f);
	}

	TestTrue(TEXT("wraps to m1"), Viewer->Cycle(TEXT("s1"), Status));
	TestEqual(TEXT("selections after the wrap"), Selections(), Selected(TEXT("m1")));
	UMaterialInstanceDynamic* Again = Shown(*Viewer);
	TestTrue(TEXT("m1's texture again"), Again && Map(*Again, TEXT("BaseColorTexture")) == FirstBase);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadReleaseTest, "ArchViz.ReloadRelease", MaterialFlags)

bool FArchVizReloadReleaseTest::RunTest(const FString&)
{
	// A reload frees the old scene's textures at once, not at the engine's next
	// periodic collection a minute on (T-668): several R in that minute held as
	// many copies in video memory. A failed one frees what it had made.
	const TSharedRef<FPlayWorld> Test = MakeShared<FPlayWorld>();
	AArchVizViewer* Viewer = Test->World->SpawnActor<AArchVizViewer>();
	const FString Materials = MaterialRow(TEXT("m1"), TEXT("Oak"), TEXT("library"), *Tile(TwoFeet, TwoFeet), TexturesA());
	if (!TestTrue(TEXT("package"), WritePackage(Scene(Materials, TEXT("\"m1\""), TEXT("m1")))))
	{
		return false;
	}
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(PackageDir(), Error)))
	{
		return false;
	}
	UMaterialInstanceDynamic* Material = Shown(*Viewer);
	const TWeakObjectPtr<UTexture> Old = Material ? Map(*Material, TEXT("BaseColorTexture")) : nullptr;
	TestTrue(TEXT("a texture to watch"), Old.IsValid());
	// A changed file: an unchanged one stays, with the scene that takes it.
	TestTrue(TEXT("written"), Put(TEXT("assets/textures/a_base.png"), Png(false, 11)) &&
		ArchViz::Tests::Seal(PackageDir()));
	TestTrue(TEXT("reloads"), Viewer->Reload(Error));

	// Collected at the end of a frame: give it a few.
	const TSharedRef<int32> Frames = MakeShared<int32>(0);
	AddCommand(new FFunctionLatentCommand([this, Test, Old, Frames]() {
		if (++*Frames < 5)
		{
			return false;
		}
		TestTrue(TEXT("the old texture is gone"), !Old.IsValid(true));
		return true;
	}));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizTextureFallbackTest, "ArchViz.TextureFallback", MaterialFlags)

bool FArchVizTextureFallbackTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.World->SpawnActor<AArchVizViewer>();
	const FString Materials = FString::Join(
		TArray<FString>{
			// A file missing, a file that is no PNG, and a Generated material.
			MaterialRow(TEXT("m1"), TEXT("Gone"), TEXT("library"), *Tile(TwoFeet, TwoFeet),
				TEXT(",\"textures\":{\"base_color\":\"assets/textures/missing.png\"}")),
			MaterialRow(TEXT("m2"), TEXT("Broken"), TEXT("library"), *Tile(TwoFeet, TwoFeet),
				TEXT(",\"textures\":{\"base_color\":\"assets/textures/bad.png\"}")),
			MaterialRow(TEXT("m3"), TEXT("Made"), TEXT("generated"), *Tile(TwoFeet, TwoFeet), TexturesA()) },
		TEXT(","));
	if (!TestTrue(TEXT("package"), WritePackage(Scene(Materials, TEXT("\"m1\",\"m2\",\"m3\""), TEXT("m1")))))
	{
		return false;
	}
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(PackageDir(), Error)))
	{
		return false;
	}
	// The scene loads; the material that cannot be read shows its Proxy values.
	UMaterialInstanceDynamic* Gone = Shown(*Viewer);
	if (TestNotNull(TEXT("m1 shows"), Gone))
	{
		TestEqual(TEXT("no base map"), Scalar(*Gone, TEXT("UseBaseColorMap")), 0.0f);
		TestEqual(TEXT("flat"), Scalar(*Gone, TEXT("Checker")), 0.0f);
		TestTrue(TEXT("its Proxy color"), Color(*Gone).Equals(FLinearColor::FromSRGBColor(FColor(200, 100, 50)), 1e-4f));
	}
	const TArray<FString>& Proposed = Viewer->Loaded().Proposed;
	TestTrue(TEXT("the missing file is listed"), Contains(Proposed, TEXT("Gone material: Proxy")));
	TestTrue(TEXT("the broken file is listed"), Contains(Proposed, TEXT("Broken material: Proxy")));
	TestTrue(TEXT("the Generated material is listed"), Contains(Proposed, TEXT("Made material: Generated")));
	TestEqual(TEXT("and nothing else"), Proposed.Num(), 3);

	FString Status;
	TestTrue(TEXT("cycles past the broken one"), Viewer->Cycle(TEXT("s1"), Status));
	TestTrue(TEXT("again"), Viewer->Cycle(TEXT("s1"), Status));
	UMaterialInstanceDynamic* Made = Shown(*Viewer);
	if (TestNotNull(TEXT("m3 shows"), Made))
	{
		TestEqual(TEXT("a Generated material is textured"), Scalar(*Made, TEXT("UseBaseColorMap")), 1.0f);
	}
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizMaterialSceneTest, "ArchViz.MaterialScene", MaterialFlags)

bool FArchVizMaterialSceneTest::RunTest(const FString&)
{
	// A Proxy exported for its license is listed by the material's name.
	const FString Json = Scene(
		MaterialRow(TEXT("u1"), TEXT("Oak"), TEXT("proxy"), TEXT("null"), TEXT("")), TEXT("\"u1\""), TEXT("u1"),
		TEXT(",\"proposed_items\":[{\"collection\":\"materials\",\"entity\":\"u1\",\"field\":\"/asset\",")
		TEXT("\"proposed_display\":\"Proxy values: its license class is Restricted\"}]"));
	ArchViz::FScene Parsed;
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("parses: %s"), *Error), ArchViz::ParseScene(Json, Parsed, Error)))
	{
		return false;
	}
	TestEqual(TEXT("listed under its name"), ArchViz::ProposedList(Parsed),
		TArray<FString>({ TEXT("Oak asset: Proxy values: its license class is Restricted") }));

	// A texture path that leaves the package is refused, as a mesh path is.
	for (const TCHAR* Path : { TEXT("../x.png"), TEXT("/x.png"), TEXT("C:/x.png") })
	{
		const FString Bad = Scene(
			MaterialRow(TEXT("u1"), TEXT("Oak"), TEXT("library"), TEXT("null"),
				*FString::Printf(TEXT(",\"textures\":{\"base_color\":\"%s\"}"), Path)),
			TEXT("\"u1\""), TEXT("u1"));
		TestFalse(*FString::Printf(TEXT("refuses %s"), Path), ArchViz::ParseScene(Bad, Parsed, Error));
	}
	// A material row that lacks its id is incomplete.
	TestFalse(TEXT("a material without an id"),
		ArchViz::ParseScene(Scene(TEXT("{\"name\":\"x\"}"), TEXT("\"u1\""), TEXT("u1")), Parsed, Error));
	return true;
}

#endif
