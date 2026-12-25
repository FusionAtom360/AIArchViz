// SPDX-License-Identifier: MIT
// What selections.json says the document had (T-637; spec 12.3): kept with a
// choice over R, and the file the CLI's tests import.

#include "ArchVizInteractionHelpers.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "HAL/PlatformFileManager.h"
#include "Interfaces/IPluginManager.h"

namespace
{
	using namespace ArchViz::Tests::Interaction;

	/** fixtures/selections of the repo, above the plugin or the host. */
	FString SelectionsFixture()
	{
		const TSharedPtr<IPlugin> Plugin = IPluginManager::Get().FindPlugin(TEXT("ArchVizBridge"));
		for (const TCHAR* Up : { TEXT("../../fixtures"), TEXT("../../../../fixtures") })
		{
			FString Candidate = FPaths::ConvertRelativePathToFull(
				(Plugin ? Plugin->GetBaseDir() : FString()) / Up / TEXT("selections"));
			FPaths::CollapseRelativeDirectories(Candidate);
			if (FPaths::FileExists(Candidate / TEXT("package/scene.json")))
			{
				return Candidate;
			}
		}
		return FString();
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSelectionsDocumentTest, "ArchViz.SelectionsDocument", InteractionFlags)

bool FArchVizSelectionsDocumentTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	FString Status;
	Viewer->Cycle(TEXT("s1"), Status);
	Viewer->Cycle(TEXT("s3"), Status);

	// Exported again with nothing new in these slots: both choices stay, and
	// so does what the document had.
	FString Error;
	TestTrue(TEXT("written"), WriteScene(Scene(40, TEXT("m1"), true, TEXT("null"))));
	TestTrue(TEXT("reloads"), Viewer->Reload(Error));
	Viewer->Cycle(TEXT("s2"), Status);
	TestEqual(TEXT("after the same document"), Selections(),
		Expected(TEXT("m2"), TEXT("l2"), TEXT("m4"), TEXT("v2"), TEXT("m5"), TEXT("m1")));

	// The document chooses for the wall: the choice made before it goes.
	TestTrue(TEXT("written"), WriteScene(Scene(40, TEXT("m2"), true, TEXT("null"))));
	TestTrue(TEXT("reloads"), Viewer->Reload(Error));
	Viewer->Cycle(TEXT("s2"), Status);
	TestEqual(TEXT("after a newer document"), Selections(),
		Expected(TEXT("m2"), TEXT("l3"), TEXT("m4"), TEXT("v2"), TEXT("m5"), TEXT("m2")));
	return true;
}

/**
 * On the CLI's own package (fixtures/selections/package), E changes the first
 * slot and the file is the committed one, which `cargo test -p archviz-cli`
 * imports.
 */
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizSelectionsFileTest, "ArchViz.SelectionsFile", InteractionFlags)

bool FArchVizSelectionsFileTest::RunTest(const FString&)
{
	const FString Fixture = SelectionsFixture();
	const FString Copy = PackageDir() / TEXT("selections");
	IFileManager::Get().DeleteDirectory(*Copy, false, true);
	if (!TestFalse(TEXT("the fixture"), Fixture.IsEmpty()) ||
		!TestTrue(TEXT("copied"),
			FPlatformFileManager::Get().GetPlatformFile().CopyDirectoryTree(*Copy, *(Fixture / TEXT("package")), true)))
	{
		return false;
	}
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	FString Error;
	const bool bOpened = Viewer->Open(Copy, Error);
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), bOpened))
	{
		return false;
	}
	FString Status;
	TestTrue(TEXT("cycles"), Viewer->Cycle(TEXT("0a0a0a0a-0a0a-0a0a-0a0a-0a0a0a0a0a0a"), Status));
	FString Written, Committed;
	TestTrue(TEXT("written"), FFileHelper::LoadFileToString(Written, *(Copy / TEXT("selections.json"))));
	FFileHelper::LoadFileToString(Committed, *(Fixture / TEXT("selections.json")));
	TestEqual(TEXT("the file the CLI's test imports"), Written, Committed);
	return true;
}

#endif
