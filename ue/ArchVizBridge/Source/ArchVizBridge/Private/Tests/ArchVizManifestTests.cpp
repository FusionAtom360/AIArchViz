// SPDX-License-Identifier: MIT
// The package's files are checked against manifest.sha256 as they are read
// (T-642): a load or reload is refused by the first that differs or is not
// listed, and a missing manifest is waited for.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "ArchVizAssets.h"
#include "ArchVizLoading.h"
#include "ArchVizQuadGlb.h"
#include "ArchVizSeal.h"
#include "ImageUtils.h"

using namespace ArchViz::Tests::Interaction;
using ArchViz::EScreen;
using ArchViz::Tests::QuadGlb;
using ArchViz::Tests::Seal;
using ArchViz::Tests::TetrahedronGlb;

namespace
{
	const TCHAR* const Mesh = TEXT("assets/e1.glb");
	const TCHAR* const Model = TEXT("assets/m.glb");
	const TCHAR* const Wood = TEXT("assets/textures/wood.png");
	const TCHAR* const Skin = TEXT("assets/skin.png");

	bool Png(const TCHAR* Path, int32 Size)
	{
		TArray<FColor> Pixels;
		Pixels.Init(FColor(200, 100, 50), Size * Size);
		TArray64<uint8> Bytes;
		FImageUtils::PNGCompressImageArray(Size, Size, Pixels, Bytes);
		return FFileHelper::SaveArrayToFile(Bytes, *(PackageDir() / Path));
	}

	bool Put(const TCHAR* Path, const TArray<uint8>& Bytes)
	{
		return FFileHelper::SaveArrayToFile(Bytes, *(PackageDir() / Path));
	}

	FString CheckedScene(const TCHAR* Name)
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"%s\"},\"fiducials\":[],\"elements\":[")
			TEXT("{\"id\":\"wall\",\"kind\":\"wall\",\"mesh\":\"assets/e1.glb\",\"translation\":[0,0,0],")
			TEXT("\"material_slots\":{\"left\":\"wood\"}},")
			TEXT("{\"id\":\"bench\",\"kind\":\"occurrence\",\"mesh\":\"assets/m.glb\",\"rotation\":0,")
			TEXT("\"translation\":[9000000000,0,0]}],")
			TEXT("\"materials\":[{\"id\":\"wood\",\"name\":\"Wood\",\"fidelity\":\"sampled\",\"base_color\":[1,2,3],")
			TEXT("\"roughness\":500,\"metallic\":0,\"textures\":{\"base_color\":\"assets/textures/wood.png\"}}]}"),
			Name);
	}

	/** A wall with a textured material and a model with a textured pane. */
	bool WriteChecked()
	{
		IFileManager::Get().DeleteDirectory(*PackageDir(), false, true);
		return FFileHelper::SaveStringToFile(CheckedScene(TEXT("Test")), *(PackageDir() / TEXT("scene.json")),
				   FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) &&
			Put(Mesh, TetrahedronGlb()) && Put(Model, QuadGlb(1, 2, TEXT("skin.png"), TEXT("pane"))) &&
			Png(Wood, 2) && Png(Skin, 2) && Seal(PackageDir());
	}

	/** Takes the line of `Path` out of the manifest. */
	bool Unlist(const TCHAR* Path)
	{
		const FString File = PackageDir() / TEXT("manifest.sha256");
		TArray<FString> Lines;
		FFileHelper::LoadFileToStringArray(Lines, *File);
		const int32 Before = Lines.Num();
		Lines.RemoveAll([&](const FString& Line) { return Line.EndsWith(FString(TEXT("  ")) + Path); });
		return Lines.Num() == Before - 1 &&
			FFileHelper::SaveStringArrayToFile(Lines, *File, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	}

	bool Unmade()
	{
		return IFileManager::Get().Delete(*(PackageDir() / TEXT("manifest.sha256")));
	}

	void Frames(AArchVizPawn& Pawn, int32 Count)
	{
		for (int32 I = 0; I < Count; ++I)
		{
			Pawn.UpdateScreen(0.05f);
		}
	}

	/** Frames until the loading screen leaves Loading. */
	void Out(AArchVizPawn& Pawn)
	{
		for (int32 I = 0; I < 1000 && Pawn.GetScreen().State == EScreen::Loading; ++I)
		{
			Pawn.UpdateScreen(0.05f);
		}
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizManifestTest, "ArchViz.Manifest", InteractionFlags)

bool FArchVizManifestTest::RunTest(const FString&)
{
	// The hash is the one the exporter writes.
	TestEqual(TEXT("SHA-256"), ArchViz::Sha256Hex({ 'a', 'b', 'c' }),
		FString(TEXT("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")));

	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	FString Error;
	// selections.json has no line and is not checked.
	if (!TestTrue(TEXT("package"), WriteChecked() &&
			FFileHelper::SaveStringToFile(TEXT("{"), *(PackageDir() / TEXT("selections.json")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	const FString Shown = Viewer->Loaded().Scene.ProjectName;

	struct FCase
	{
		const TCHAR* Name;
		TFunction<bool()> Break;
		const TCHAR* Says;
	};
	const FCase Cases[] = {
		{ TEXT("a changed mesh"), []() { return Put(Mesh, QuadGlb(2, 2)); },
			TEXT("assets/e1.glb differs from manifest.sha256") },
		{ TEXT("a changed scene.json"),
			[]() {
				return FFileHelper::SaveStringToFile(CheckedScene(TEXT("Other")),
					*(PackageDir() / TEXT("scene.json")), FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
			},
			TEXT("scene.json differs from manifest.sha256") },
		{ TEXT("a changed material texture"), []() { return Png(Wood, 4); },
			TEXT("assets/textures/wood.png differs from manifest.sha256") },
		{ TEXT("a changed model"), []() { return Put(Model, QuadGlb(1, 3, TEXT("skin.png"), TEXT("pane"))); },
			TEXT("assets/m.glb differs from manifest.sha256") },
		{ TEXT("a changed model texture"), []() { return Png(Skin, 4); },
			TEXT("assets/skin.png differs from manifest.sha256") },
		{ TEXT("a mesh without a line"), []() { return Unlist(Mesh); }, TEXT("assets/e1.glb is not in manifest.sha256") },
		{ TEXT("a texture without a line"), []() { return Unlist(Wood); },
			TEXT("assets/textures/wood.png is not in manifest.sha256") },
		{ TEXT("scene.json without a line"), []() { return Unlist(TEXT("scene.json")); },
			TEXT("scene.json is not in manifest.sha256") },
		// A listed texture that is gone would else be drawn as a stand-in.
		{ TEXT("a listed texture that is gone"),
			[]() { return IFileManager::Get().Delete(*(PackageDir() / Wood)); },
			TEXT("cannot read assets/textures/wood.png") },
	};
	for (const FCase& Case : Cases)
	{
		// A first load.
		if (!TestTrue(Case.Name, WriteChecked() && Case.Break()))
		{
			return false;
		}
		FPlayWorld Fresh;
		AArchVizViewer* First = Fresh.Viewer();
		TestFalse(Case.Name, First->Open(PackageDir(), Error));
		TestEqual(Case.Name, Error, FString(Case.Says));
		TestFalse(Case.Name, First->HasScene());

		// A reload keeps the scene when it fails. The manifest does not move
		// during it, so this is not a package being written.
		if (!TestTrue(Case.Name, WriteChecked() && Viewer->Open(PackageDir(), Error) && Case.Break()))
		{
			return false;
		}
		bool bStillWriting = false;
		const bool bReloaded = Viewer->Reload(Error, &bStillWriting);
		TestFalse(Case.Name, bStillWriting);
		// Unchanged by its line, a file is taken from the scene and not read.
		const bool bReused = FString(Case.Name).StartsWith(TEXT("a changed")) && !FString(Case.Name).Contains(TEXT("scene"));
		const bool bGone = FString(Case.Name).Contains(TEXT("gone"));
		TestEqual(Case.Name, bReloaded, bReused || bGone);
		if (!bReloaded)
		{
			TestEqual(Case.Name, Error, FString(Case.Says));
		}
		TestEqual(Case.Name, Viewer->Loaded().Scene.ProjectName, Shown);
		TestEqual(Case.Name, Test.Tagged(TEXT("wall")), 1);
	}

	// A file whose line changed is read again, and refused if it differs.
	TestTrue(TEXT("package"), WriteChecked() && Viewer->Open(PackageDir(), Error));
	TestTrue(TEXT("changed"), Png(Wood, 4) && Seal(PackageDir()) && Png(Wood, 8));
	TestFalse(TEXT("refused"), Viewer->Reload(Error));
	TestEqual(TEXT("by name"), Error, FString(TEXT("assets/textures/wood.png differs from manifest.sha256")));
	TestEqual(TEXT("the scene stays"), Test.Tagged(TEXT("wall")), 1);
	TestTrue(TEXT("sealed"), Seal(PackageDir()));
	TestTrue(TEXT("then taken"), Viewer->Reload(Error));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizManifestWaitTest, "ArchViz.ManifestWait", InteractionFlags)

bool FArchVizManifestWaitTest::RunTest(const FString&)
{
	AddExpectedError(TEXT("manifest.sha256"), EAutomationExpectedErrorFlags::Contains, 0);
	// A first load waits for the manifest, as R does.
	if (!TestTrue(TEXT("package"), WriteChecked() && Unmade()))
	{
		return false;
	}
	{
		FPlayWorld Test;
		AArchVizViewer* Viewer = Test.Viewer();
		AArchVizPawn* Pawn = Test.Pawn(Viewer);
		Pawn->LightReading = [](double&, double&) { return false; };
		Pawn->StartScreen(PackageDir());
		Frames(*Pawn, 20);
		TestEqual(TEXT("waits"), Pawn->GetScreen().State, EScreen::Loading);
		TestFalse(TEXT("nothing yet"), Viewer->HasScene());
		TestTrue(TEXT("finished"), Seal(PackageDir()));
		Out(*Pawn);
		TestEqual(TEXT("loaded"), Pawn->GetScreen().State, EScreen::Settling);
		TestTrue(TEXT("placed"), Viewer->HasScene());
	}

	// One that never comes is a damaged package.
	TestTrue(TEXT("package"), WriteChecked() && Unmade());
	FPlayWorld Test;
	AArchVizPawn* Pawn = Test.Pawn(Test.Viewer());
	Pawn->StartScreen(PackageDir());
	Frames(*Pawn, 60);
	TestEqual(TEXT("still waits after 3 s"), Pawn->GetScreen().State, EScreen::Loading);
	Out(*Pawn);
	TestEqual(TEXT("gives up"), Pawn->GetScreen().State, EScreen::Failed);
	TestEqual(TEXT("and says why"), Pawn->GetScreen().Error, FString(TEXT("manifest.sha256 is missing")));

	// Files of a write under way do not match: waited for, not refused.
	TestTrue(TEXT("package"), WriteChecked() && Png(Wood, 4));
	AArchVizViewer* Viewer = Test.Viewer();
	int32 Reads = 0;
	Viewer->AfterRead = [&Reads]() {
		if (++Reads == 1)
		{
			Seal(PackageDir(), TEXT("\n"));
		}
	};
	AArchVizPawn* Second = Test.Pawn(Viewer);
	Second->LightReading = [](double&, double&) { return false; };
	Second->StartScreen(PackageDir());
	Out(*Second);
	TestEqual(TEXT("taken by the next try"), Second->GetScreen().State, EScreen::Settling);
	TestEqual(TEXT("two reads"), Reads, 2);
	Viewer->AfterRead = nullptr;
	return true;
}

#endif
