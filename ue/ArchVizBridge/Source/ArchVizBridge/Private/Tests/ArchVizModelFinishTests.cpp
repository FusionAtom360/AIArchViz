// SPDX-License-Identifier: MIT
// A model's emission and alpha (T-630): read from the stored form and drawn by
// the model master materials.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizAssets.h"
#include "ArchVizModel.h"
#include "ArchVizQuadGlb.h"
#include "Engine/StaticMesh.h"
#include "HAL/FileManager.h"
#include "ImageUtils.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/AutomationTest.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "StaticMeshResources.h"

namespace
{
	/** A 2 by 2 image of one see-through blue, as the converter keeps an alpha map. */
	TArray<uint8> FinishPng()
	{
		TArray<FColor> Pixels;
		Pixels.Init(FColor(40, 80, 200, 90), 4);
		TArray64<uint8> Png;
		FImageUtils::PNGCompressImageArray(2, 2, Pixels, Png);
		return TArray<uint8>(Png.GetData(), static_cast<int32>(Png.Num()));
	}

	/** One finish, and the master material and parameters it must give. */
	struct FFinishCase
	{
		const TCHAR* File;
		const TCHAR* Finish;
		const TCHAR* Master;
		EBlendMode Blend;
		bool bShadow;
	};

	const FFinishCase FinishCases[] = {
		{ TEXT("plain.glb"), TEXT(""), TEXT("M_ArchVizWorldAligned"), BLEND_Opaque, true },
		{ TEXT("glow.glb"),
			TEXT("\"emissiveFactor\":[1,0.5,0],\"emissiveTexture\":{\"index\":0},")
			TEXT("\"extensions\":{\"KHR_materials_emissive_strength\":{\"emissiveStrength\":4}},"),
			TEXT("M_ArchVizModel"), BLEND_Opaque, true },
		{ TEXT("cut.glb"), TEXT("\"alphaMode\":\"MASK\",\"alphaCutoff\":0.25,"), TEXT("M_ArchVizModelMasked"),
			BLEND_Masked, true },
		{ TEXT("blend.glb"), TEXT("\"alphaMode\":\"BLEND\","), TEXT("M_ArchVizModelBlend"), BLEND_Translucent,
			false },
	};
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizModelFinishTest, "ArchViz.ModelFinish",
	EAutomationTestFlags_ApplicationContextMask | EAutomationTestFlags::EngineFilter)

bool FArchVizModelFinishTest::RunTest(const FString&)
{
	const FString Dir = FPaths::ProjectIntermediateDir() / TEXT("ArchVizModelFinish");
	IFileManager::Get().DeleteDirectory(*Dir, false, true);
	TArray<TPair<FString, TArray<uint8>>> Files = { { TEXT("skin.png"), FinishPng() } };
	for (const FFinishCase& Case : FinishCases)
	{
		// The quad's own images are its base color's; the emissive map is the same file.
		Files.Emplace(Case.File, ArchViz::Tests::QuadGlb(1, 1, TEXT("skin.png"), TEXT("m"), Case.Finish));
	}
	FString Manifest;
	for (const TPair<FString, TArray<uint8>>& File : Files)
	{
		FFileHelper::SaveArrayToFile(File.Value, *(Dir / File.Key));
		Manifest += FString::Printf(TEXT("%s  %s\n"), *ArchViz::Sha256Hex(File.Value), *File.Key);
	}
	FFileHelper::SaveStringToFile(Manifest, *(Dir / TEXT("manifest.sha256")),
		FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);

	ArchViz::FAssetSet Assets(Dir, nullptr);
	ArchViz::FModelSet Models;
	for (const FFinishCase& Case : FinishCases)
	{
		FString Error;
		if (!TestTrue(*FString::Printf(TEXT("%s loads: %s"), Case.File, *Error),
				Models.Add(Case.File, Assets, {}, Error)))
		{
			AddError(Error);
			continue;
		}
		const ArchViz::FModelSet::FEntry* Entry = Models.Find(Case.File);
		UMaterialInstanceDynamic* Material = Cast<UMaterialInstanceDynamic>(Entry->Materials[0].Get());
		TestEqual(TEXT("its master"), Material->Parent->GetName(), FString(Case.Master));
		TestEqual(TEXT("its blend mode"), static_cast<int32>(Material->GetBlendMode()),
			static_cast<int32>(Case.Blend));
		TestEqual(*FString::Printf(TEXT("%s casts a shadow"), Case.File),
			static_cast<bool>(Entry->Mesh->GetRenderData()->LODResources[0].Sections[0].bCastShadow), Case.bShadow);
	}

	const auto Of = [&Models](const TCHAR* File) {
		return Cast<UMaterialInstanceDynamic>(Models.Find(File)->Materials[0].Get());
	};
	const auto Scalar = [](UMaterialInstanceDynamic* Material, const TCHAR* Name) {
		float Value = -1;
		Material->GetScalarParameterValue(Name, Value);
		return Value;
	};
	UMaterialInstanceDynamic* Glow = Of(TEXT("glow.glb"));
	FLinearColor Emissive;
	Glow->GetVectorParameterValue(TEXT("Emissive"), Emissive);
	TestEqual(TEXT("the color times the strength"), Emissive, FLinearColor(4, 2, 0, 1));
	TestEqual(TEXT("its luminance"), Scalar(Glow, TEXT("Luminance")), ArchViz::ModelEmissiveNits);
	TestEqual(TEXT("its emissive map is used"), Scalar(Glow, TEXT("UseEmissiveMap")), 1.f);
	UTexture* Map = nullptr;
	Glow->GetTextureParameterValue(TEXT("EmissiveTexture"), Map);
	TestTrue(TEXT("the emissive map is read as sRGB"), Map && Map->SRGB);

	UMaterialInstanceDynamic* Cut = Of(TEXT("cut.glb"));
	TestEqual(TEXT("the cutoff"), Scalar(Cut, TEXT("Cutoff")), 0.25f);
	TestEqual(TEXT("the opacity"), Scalar(Cut, TEXT("Opacity")), 1.f);
	TestEqual(TEXT("no light"), Scalar(Cut, TEXT("Luminance")), 0.f);
	Cut->GetTextureParameterValue(TEXT("BaseColorTexture"), Map);
	UTexture2D* Skin = Cast<UTexture2D>(Map);
	if (TestNotNull(TEXT("the alpha map"), Skin))
	{
		const uint8* Pixels = static_cast<const uint8*>(Skin->GetPlatformData()->Mips[0].BulkData.LockReadOnly());
		TestEqual(TEXT("its alpha is kept"), static_cast<int32>(Pixels ? Pixels[3] : 0), 90);
		Skin->GetPlatformData()->Mips[0].BulkData.Unlock();
	}

	// Any other extension is still refused: this name closes the materials and lists one.
	ArchViz::FModel Model;
	FString Error;
	const TArray<uint8> Other = ArchViz::Tests::QuadGlb(
		1, 1, nullptr, TEXT("x\"}],\"extensionsUsed\":[\"KHR_other\"],\"more\":[{\"n\":\""));
	TestFalse(TEXT("another extension is an error"), ArchViz::ReadModelGlb(Other, Model, Error));
	TestTrue(*Error, Error.Contains(TEXT("stored form")));

	IFileManager::Get().DeleteDirectory(*Dir, false, true);
	return true;
}

#endif
