// SPDX-License-Identifier: MIT
// R while the app keeps the package up to date (T-666): a package still being
// written is waited for, and a choice made with E is kept while the document
// says nothing new about its slot.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	const TCHAR* const Missing = TEXT("not reloaded: manifest.sha256 is missing");

	bool Unfinish()
	{
		return IFileManager::Get().Delete(*(PackageDir() / TEXT("manifest.sha256")));
	}

	/** Runs the pawn's wait for `Seconds`. */
	void Wait(AArchVizPawn& Pawn, float Seconds)
	{
		for (float T = 0; T < Seconds; T += 0.1f)
		{
			Pawn.UpdateReload(0.1f);
		}
	}

	double WallX(const AArchVizViewer& Viewer)
	{
		const AActor* Wall = Viewer.Loaded().Actors.FindRef(TEXT("wall"));
		return Wall ? Wall->GetActorLocation().X : -1;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadUnfinishedTest, "ArchViz.ReloadUnfinished", InteractionFlags)

bool FArchVizReloadUnfinishedTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);

	// No manifest: the scene stays, and R tries again.
	const FString Moved = Scene(40, TEXT("m1"), true, TEXT("null"));
	TestTrue(TEXT("rewritten"), WriteScene(Moved) && Unfinish());
	Reload(*Pawn);
	TestEqual(TEXT("kept on screen"), WallX(*Viewer), 0.0);
	TestEqual(TEXT("says it waits"), Pawn->GetStatus(),
		FString(TEXT("the package is being written, trying again")));
	Wait(*Pawn, 1);
	TestEqual(TEXT("still kept"), WallX(*Viewer), 0.0);
	TestTrue(TEXT("finished"), ArchViz::Tests::Seal(PackageDir()));
	Wait(*Pawn, 1);
	TestEqual(TEXT("loaded once finished"), WallX(*Viewer), 4000.0);
	TestEqual(TEXT("says so"), Pawn->GetStatus(), FString(TEXT("reloaded")));
	TestEqual(TEXT("one wall"), Test.Tagged(TEXT("wall")), 1);

	// It gives up after a short time, and stops trying.
	TestTrue(TEXT("unfinished"), Unfinish());
	Reload(*Pawn);
	Wait(*Pawn, 8);
	TestEqual(TEXT("gives up"), Pawn->GetStatus(), FString(Missing));
	TestTrue(TEXT("finished late"), WriteScene(Scene(0, TEXT("m1"), true, TEXT("null"))));
	Wait(*Pawn, 1);
	TestEqual(TEXT("waits for R"), WallX(*Viewer), 4000.0);
	TestEqual(TEXT("one wall still"), Test.Tagged(TEXT("wall")), 1);

	// A manifest that changes while the package is read.
	int32 Reads = 0;
	Viewer->AfterRead = [&Reads]() {
		if (++Reads == 1)
		{
			ArchViz::Tests::Seal(PackageDir(), TEXT("\n"));
		}
	};
	Reload(*Pawn);
	TestEqual(TEXT("not taken"), WallX(*Viewer), 4000.0);
	Wait(*Pawn, 1);
	TestEqual(TEXT("taken by the next try"), WallX(*Viewer), 0.0);
	TestEqual(TEXT("two reads"), Reads, 2);
	Viewer->AfterRead = nullptr;
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadChoicesTest, "ArchViz.ReloadChoices", InteractionFlags)

bool FArchVizReloadChoicesTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	FString Status;
	TestTrue(TEXT("wall material"), Viewer->Cycle(TEXT("s1"), Status));
	TestTrue(TEXT("type material"), Viewer->Cycle(TEXT("s3"), Status));
	TestTrue(TEXT("chosen"), Colored(*Viewer, TEXT("wall"), TEXT("m2")) && Colored(*Viewer, TEXT("eq1"), TEXT("m4")));

	// The document says the same: both choices stay, over any number of R.
	FString Error;
	for (int32 I = 0; I < 2; ++I)
	{
		TestTrue(TEXT("written"), WriteScene(Scene(40 + I, TEXT("m1"), true, TEXT("null"))));
		TestTrue(TEXT("reloads"), Viewer->Reload(Error));
		TestTrue(TEXT("wall keeps the choice"), Colored(*Viewer, TEXT("wall"), TEXT("m2")));
		TestTrue(TEXT("type keeps the choice"), Colored(*Viewer, TEXT("eq2"), TEXT("m4")));
	}

	// The document changes the wall's option: it shows the document's, though
	// the same as the choice had been; the other choice stays.
	TestTrue(TEXT("back to the first"), Viewer->Cycle(TEXT("s1"), Status));
	TestTrue(TEXT("written"), WriteScene(Scene(0, TEXT("m2"), true, TEXT("null"))));
	TestTrue(TEXT("reloads"), Viewer->Reload(Error));
	TestTrue(TEXT("wall shows the document's"), Colored(*Viewer, TEXT("wall"), TEXT("m2")));
	TestTrue(TEXT("type keeps the choice"), Colored(*Viewer, TEXT("eq1"), TEXT("m4")));
	TestTrue(TEXT("choose again"), Viewer->Cycle(TEXT("s1"), Status));
	TestTrue(TEXT("written again"), WriteScene(Scene(0, TEXT("m1"), true, TEXT("null"))));
	TestTrue(TEXT("reloads"), Viewer->Reload(Error));
	TestTrue(TEXT("a changed document wins"), Colored(*Viewer, TEXT("wall"), TEXT("m1")));

	// Opening again starts from the document.
	TestTrue(TEXT("choose"), Viewer->Cycle(TEXT("s1"), Status));
	Open(*this, *Viewer);
	TestTrue(TEXT("opened as the document says"), Colored(*Viewer, TEXT("wall"), TEXT("m1")));
	return true;
}

#endif
