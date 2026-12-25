// SPDX-License-Identifier: MIT
// R reads and builds only the files whose line in manifest.sha256 changed; the
// rest comes from the scene on screen (T-669).

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "ArchVizAssets.h"
#include "ArchVizModel.h"
#include "ArchVizQuadGlb.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "ImageUtils.h"
#include "ProceduralMeshComponent.h"
#include "StaticMeshResources.h"

using namespace ArchViz::Tests::Interaction;
using ArchViz::Tests::QuadGlb;
using ArchViz::Tests::TetrahedronGlb;

namespace
{
	const TCHAR* const Wood = TEXT("assets/textures/wood.png");
	const TCHAR* const Skin = TEXT("assets/skin.png");
	const TCHAR* const Post = TEXT("assets/e2.glb");
	const TCHAR* const Chair = TEXT("assets/n.glb");

	/** A square image of `Size` pixels: the size tells one version from another. */
	bool WritePng(const TCHAR* Path, int32 Size)
	{
		TArray<FColor> Pixels;
		Pixels.Init(FColor(200, 100, 50), Size * Size);
		TArray64<uint8> Png;
		FImageUtils::PNGCompressImageArray(Size, Size, Pixels, Png);
		return FFileHelper::SaveArrayToFile(Png, *(PackageDir() / Path));
	}

	bool WriteGlb(const TCHAR* Path, const TArray<uint8>& Bytes)
	{
		return FFileHelper::SaveArrayToFile(Bytes, *(PackageDir() / Path));
	}

	/** A manifest with a line for every file of the folder, as the export writes. */
	bool WriteFullManifest()
	{
		TArray<FString> Files;
		IFileManager::Get().FindFilesRecursive(Files, *PackageDir(), TEXT("*.*"), true, false);
		Files.Sort();
		FString Text;
		for (const FString& File : Files)
		{
			FString Path = File;
			FPaths::MakePathRelativeTo(Path, *(PackageDir() + TEXT("/")));
			if (Path != TEXT("manifest.sha256") && Path != TEXT("selections.json"))
			{
				Text += LexToString(FMD5Hash::HashFile(*File)) + TEXT("  ") + Path + TEXT("\n");
			}
		}
		return FFileHelper::SaveStringToFile(
			Text, *(PackageDir() / TEXT("manifest.sha256")), FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	}

	/**
	 * A textured wall, a post, two occurrences of a model with a textured
	 * `pane` and one of another model; the benches' pane has `Pane`.
	 */
	bool WriteReuseScene(const TCHAR* Pane)
	{
		const FString Bench = FString::Printf(
			TEXT("\"kind\":\"occurrence\",\"mesh\":\"assets/m.glb\",\"rotation\":0,\"material_slots\":{\"pane\":\"%s\"}"),
			Pane);
		const FString Scene = FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"Test\"},\"fiducials\":[],\"elements\":[")
			TEXT("{\"id\":\"wall\",\"kind\":\"wall\",\"mesh\":\"assets/e1.glb\",\"translation\":[0,0,0],")
			TEXT("\"material_slots\":{\"left\":\"wood\"}},")
			TEXT("{\"id\":\"post\",\"kind\":\"wall\",\"mesh\":\"assets/e2.glb\",\"translation\":[5000000000,0,0]},")
			TEXT("{\"id\":\"b1\",\"translation\":[9000000000,0,0],%s},")
			TEXT("{\"id\":\"b2\",\"translation\":[12000000000,0,0],%s},")
			TEXT("{\"id\":\"c1\",\"kind\":\"occurrence\",\"mesh\":\"assets/n.glb\",\"rotation\":1,")
			TEXT("\"translation\":[15000000000,0,0]}],")
			TEXT("\"materials\":[{\"id\":\"wood\",\"name\":\"Wood\",\"fidelity\":\"sampled\",\"base_color\":[1,2,3],")
			TEXT("\"roughness\":500,\"metallic\":0,\"textures\":{\"base_color\":\"assets/textures/wood.png\"}},")
			TEXT("{\"id\":\"glass\",\"name\":\"Glass\",\"fidelity\":\"proxy\",\"base_color\":[1,2,3],\"roughness\":0,")
			TEXT("\"metallic\":0,\"transparency\":{\"opacity\":200,\"roughness\":0,\"tint\":[200,220,230]}}]}"),
			*Bench, *Bench);
		return FFileHelper::SaveStringToFile(
			Scene, *(PackageDir() / TEXT("scene.json")), FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	}

	bool WriteReusePackage()
	{
		IFileManager::Get().DeleteDirectory(*PackageDir(), false, true);
		return WriteReuseScene(TEXT("wood")) && WriteGlb(TEXT("assets/e1.glb"), TetrahedronGlb()) &&
			WriteGlb(Post, TetrahedronGlb()) && WriteGlb(TEXT("assets/m.glb"), QuadGlb(1, 2, TEXT("skin.png"), TEXT("pane"))) &&
			WriteGlb(Chair, QuadGlb(3, 1)) && WritePng(Wood, 2) && WritePng(Skin, 2) && WriteFullManifest();
	}

	FString Read(const AArchVizViewer& Viewer)
	{
		TArray<FString> Files = Viewer.Loaded().Assets->Read();
		Files.Sort();
		return FString::Join(Files, TEXT(","));
	}

	FString Looks(const UPrimitiveComponent& Component)
	{
		FString Out;
		for (int32 I = 0; I < Component.GetNumMaterials(); ++I)
		{
			const UMaterialInstanceDynamic* Material = Cast<UMaterialInstanceDynamic>(Component.GetMaterial(I));
			if (!Material)
			{
				Out += TEXT(" none");
				continue;
			}
			Out += TEXT(" ") + Material->Parent->GetName();
			for (const FScalarParameterValue& Value : Material->ScalarParameterValues)
			{
				Out += FString::Printf(TEXT(" %s=%g"), *Value.ParameterInfo.Name.ToString(), Value.ParameterValue);
			}
			for (const FVectorParameterValue& Value : Material->VectorParameterValues)
			{
				Out += TEXT(" ") + Value.ParameterInfo.Name.ToString() + TEXT("=") + Value.ParameterValue.ToString();
			}
			for (const FTextureParameterValue& Value : Material->TextureParameterValues)
			{
				const UTexture2D* Texture = Cast<UTexture2D>(Value.ParameterValue);
				Out += FString::Printf(TEXT(" %s=%d srgb %d"), *Value.ParameterInfo.Name.ToString(),
					Texture ? Texture->GetSizeX() : 0, Texture ? static_cast<int32>(Texture->SRGB) : 0);
			}
		}
		return Out;
	}

	/** What each element shows: its shape, its materials and which sections cast a shadow. */
	FString Describe(const AArchVizViewer& Viewer)
	{
		FString Out;
		for (const ArchViz::FElement& Element : Viewer.Loaded().Scene.Elements)
		{
			USceneComponent* Component = Viewer.Loaded().Elements.FindRef(Element.Id);
			Out += TEXT("\n") + Element.Id;
			if (UStaticMeshComponent* Model = Cast<UStaticMeshComponent>(Component))
			{
				const FStaticMeshLODResources& Lod = Model->GetStaticMesh()->GetRenderData()->LODResources[0];
				Out += FString::Printf(TEXT(" model %u %s"), Lod.VertexBuffers.PositionVertexBuffer.GetNumVertices(),
					*Model->Bounds.ToString());
				for (const FStaticMeshSection& Section : Lod.Sections)
				{
					Out += Section.bCastShadow ? TEXT(" shadow") : TEXT(" clear");
				}
				Out += Looks(*Model);
			}
			else if (UProceduralMeshComponent* Mesh = Cast<UProceduralMeshComponent>(Component))
			{
				Out += TEXT(" mesh ") + Mesh->Bounds.ToString();
				for (const FProcMeshVertex& Vertex : Mesh->GetProcMeshSection(0)->ProcVertexBuffer)
				{
					Out += Vertex.Position.ToString();
				}
				Out += Looks(*Mesh);
			}
		}
		return Out;
	}

	/** Whether the scene shows what a first load of the folder does now. */
	bool AsFresh(FAutomationTestBase& Test, const FPlayWorld& World, const AArchVizViewer& Viewer, const TCHAR* What)
	{
		AArchVizViewer* Fresh = World.Viewer();
		if (!Open(Test, *Fresh))
		{
			return false;
		}
		const bool bSame = Test.TestEqual(What, Describe(Viewer), Describe(*Fresh));
		ArchViz::DestroyScene(*Fresh->Loaded().Actors.FindRef(TEXT("wall"))->GetAttachParentActor());
		Fresh->Destroy();
		return bSame;
	}

	const UStaticMesh* MeshOf(const AArchVizViewer& Viewer, const TCHAR* Id)
	{
		const UStaticMeshComponent* Component = Cast<UStaticMeshComponent>(Viewer.Loaded().Elements.FindRef(Id));
		return Component ? Component->GetStaticMesh() : nullptr;
	}

	const UTexture* TextureOf(const AArchVizViewer& Viewer, const TCHAR* Id)
	{
		const UPrimitiveComponent* Component = Cast<UPrimitiveComponent>(Viewer.Loaded().Elements.FindRef(Id));
		const UMaterialInstanceDynamic* Material =
			Component ? Cast<UMaterialInstanceDynamic>(Component->GetMaterial(0)) : nullptr;
		UTexture* Out = nullptr;
		if (Material)
		{
			Material->GetTextureParameterValue(FName(TEXT("BaseColorTexture")), Out);
		}
		return Out;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadReuseTest, "ArchViz.ReloadReuse", InteractionFlags)

bool FArchVizReloadReuseTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WriteReusePackage()) || !Open(*this, *Viewer))
	{
		return false;
	}
	TestEqual(TEXT("a first load reads every file"), Read(*Viewer),
		FString(TEXT("assets/e1.glb,assets/e2.glb,assets/m.glb,assets/n.glb,assets/skin.png,assets/textures/wood.png")));

	const UStaticMesh* Bench = MeshOf(*Viewer, TEXT("b1"));
	const UStaticMesh* OldChair = MeshOf(*Viewer, TEXT("c1"));
	const UTexture* WallWood = TextureOf(*Viewer, TEXT("wall"));
	FString Error;
	const auto Reloads = [&](const TCHAR* What, const TCHAR* Files) {
		const bool bReloaded = Viewer->Reload(Error);
		TestTrue(*FString::Printf(TEXT("%s: reloads %s"), What, *Error), bReloaded);
		TestEqual(*FString::Printf(TEXT("%s: read"), What), Read(*Viewer), FString(Files));
		AsFresh(*this, Test, *Viewer, What);
	};

	Reloads(TEXT("nothing changed"), TEXT(""));
	CollectGarbage(GARBAGE_COLLECTION_KEEPFLAGS);
	TestTrue(TEXT("the same mesh"), Bench && MeshOf(*Viewer, TEXT("b1")) == Bench && IsValid(Bench));
	TestTrue(TEXT("the same texture"), WallWood && TextureOf(*Viewer, TEXT("wall")) == WallWood && IsValid(WallWood));

	TestTrue(TEXT("written"), WritePng(Wood, 4) && WriteFullManifest());
	Reloads(TEXT("a material's texture"), Wood);
	TestTrue(TEXT("the models stay"), MeshOf(*Viewer, TEXT("b1")) == Bench && MeshOf(*Viewer, TEXT("c1")) == OldChair);

	TestTrue(TEXT("written"), WritePng(Skin, 8) && WriteFullManifest());
	Reloads(TEXT("a model's texture"), Skin);
	TestTrue(TEXT("its model is rebuilt, the other stays"),
		MeshOf(*Viewer, TEXT("b1")) != Bench && MeshOf(*Viewer, TEXT("c1")) == OldChair);

	TestTrue(TEXT("written"), WriteGlb(Chair, QuadGlb(2, 2)) && WriteFullManifest());
	Reloads(TEXT("a model"), Chair);

	TestTrue(TEXT("written"), WriteGlb(Post, QuadGlb(2, 2)) && WriteFullManifest());
	Reloads(TEXT("an element's mesh"), Post);

	// Glass is scene.json's: the model is built again, from what was read.
	TestTrue(TEXT("written"), WriteReuseScene(TEXT("glass")) && WriteFullManifest());
	Reloads(TEXT("a glass pane"), TEXT(""));
	TestTrue(TEXT("casts no shadow"),
		MeshOf(*Viewer, TEXT("b1")) && !MeshOf(*Viewer, TEXT("b1"))->GetRenderData()->LODResources[0].Sections[0].bCastShadow);

	// A reload that fails keeps the scene, though it shared files with it.
	const FString Kept = Describe(*Viewer);
	const UStaticMesh* Pane = MeshOf(*Viewer, TEXT("b1"));
	TestTrue(TEXT("written"), WriteReuseScene(TEXT("wood")) && WritePng(Wood, 16) &&
		WriteGlb(Chair, TArray<uint8>{ 1, 2, 3 }) && WriteFullManifest());
	TestFalse(TEXT("fails"), Viewer->Reload(Error));
	CollectGarbage(GARBAGE_COLLECTION_KEEPFLAGS);
	TestEqual(TEXT("the scene stays"), Describe(*Viewer), Kept);
	TestTrue(TEXT("with its mesh"), MeshOf(*Viewer, TEXT("b1")) == Pane);
	TestTrue(TEXT("written"), WriteGlb(Chair, QuadGlb(1, 1)) && WriteFullManifest());
	Reloads(TEXT("after a failed reload"), TEXT("assets/n.glb,assets/textures/wood.png"));

	// A file without a line in the manifest is read every time.
	TestTrue(TEXT("written"), FFileHelper::SaveStringToFile(TEXT("finished\n"), *(PackageDir() / TEXT("manifest.sha256"))));
	Reloads(TEXT("no lines"),
		TEXT("assets/e1.glb,assets/e2.glb,assets/m.glb,assets/n.glb,assets/skin.png,assets/textures/wood.png"));

	// A manifest that moves under a first load: none of it is kept.
	TestTrue(TEXT("written"), WriteFullManifest());
	Viewer->AfterRead = []() {
		FString Text;
		FFileHelper::LoadFileToString(Text, *(PackageDir() / TEXT("manifest.sha256")));
		FFileHelper::SaveStringToFile(Text + TEXT("\n"), *(PackageDir() / TEXT("manifest.sha256")));
	};
	TestTrue(TEXT("opens"), Viewer->Open(PackageDir(), Error));
	Viewer->AfterRead = nullptr;
	Reloads(TEXT("after a moving manifest"),
		TEXT("assets/e1.glb,assets/e2.glb,assets/m.glb,assets/n.glb,assets/skin.png,assets/textures/wood.png"));
	return true;
}

#endif
