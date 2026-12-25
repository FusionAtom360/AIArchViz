// SPDX-License-Identifier: MIT
// Interaction (T-405): look-at, variant cycling, selections.json, reload and
// bookmarks (spec 12.3, 12.6; Q-123). The sky and walking are in
// ArchVizWorldTests.cpp.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "Components/InputComponent.h"
#include "Interfaces/IPluginManager.h"
#include "UnrealClient.h"

using namespace ArchViz::Tests::Interaction;

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizCycleSlotsTest, "ArchViz.CycleSlots", InteractionFlags)

bool FArchVizCycleSlotsTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m2"), true, TEXT("null")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	TestTrue(TEXT("the selected material shows from load"), Colored(*Viewer, TEXT("wall"), TEXT("m2")));
	TestTrue(TEXT("a type's slot colors one"), Colored(*Viewer, TEXT("eq1"), TEXT("m3")));
	TestTrue(TEXT("and the other"), Colored(*Viewer, TEXT("eq2"), TEXT("m3")));
	TestEqual(TEXT("nothing written by a load"), Selections(), FString());

	TestEqual(TEXT("wall"), Viewer->SlotsOf(TEXT("wall")), TArray<FString>({ TEXT("s1"), TEXT("s2") }));
	TestEqual(TEXT("occurrence"), Viewer->SlotsOf(TEXT("eq2")), TArray<FString>({ TEXT("s3") }));
	TestEqual(TEXT("door"), Viewer->SlotsOf(TEXT("door")), TArray<FString>({ TEXT("s4") }));

	// A material slot, wrapping to the first option.
	FString Status;
	TestTrue(TEXT("material cycles"), Viewer->Cycle(TEXT("s1"), Status));
	TestTrue(TEXT("recolored"), Colored(*Viewer, TEXT("wall"), TEXT("m1")));
	TestEqual(TEXT("after material"), Selections(),
		Expected(TEXT("m1"), TEXT("l1"), TEXT("m3"), TEXT("v2"), TEXT("m5"), TEXT("m2")));

	TestTrue(TEXT("lighting cycles"), Viewer->Cycle(TEXT("s2"), Status));
	TestEqual(TEXT("after lighting"), Selections(),
		Expected(TEXT("m1"), TEXT("l2"), TEXT("m3"), TEXT("v2"), TEXT("m5"), TEXT("m2")));
	TestEqual(TEXT("says which"), Viewer->Describe(TEXT("s2"), TEXT("wall")),
		FString(TEXT("W-001 lighting option 2 of 3")));
	TestTrue(TEXT("lighting leaves the color"), Colored(*Viewer, TEXT("wall"), TEXT("m1")));

	TestTrue(TEXT("a type's slot cycles"), Viewer->Cycle(TEXT("s3"), Status));
	TestTrue(TEXT("one recolored"), Colored(*Viewer, TEXT("eq1"), TEXT("m4")));
	TestTrue(TEXT("both recolored"), Colored(*Viewer, TEXT("eq2"), TEXT("m4")));

	TestTrue(TEXT("model cycles"), Viewer->Cycle(TEXT("s4"), Status));
	TestEqual(TEXT("after all"), Selections(),
		Expected(TEXT("m1"), TEXT("l2"), TEXT("m4"), TEXT("v1"), TEXT("m5"), TEXT("m2")));

	TestFalse(TEXT("no such slot"), Viewer->Cycle(TEXT("nope"), Status));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLookAtTest, "ArchViz.LookAt", InteractionFlags)

bool FArchVizLookAtTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	// A door has no collision, and is looked at all the same.
	TestEqual(TEXT("door"), Viewer->ElementAt(FVector(1020, 300, 100), FVector(1020, -300, 100)),
		FString(TEXT("door")));
	TestEqual(TEXT("nearest of two"), Viewer->ElementAt(FVector(4000, -10, 10), FVector(-100, -10, 10)),
		FString(TEXT("eq2")));
	TestEqual(TEXT("nothing"), Viewer->ElementAt(FVector(1020, 300, 100), FVector(1020, 900, 100)), FString());

	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Face(*Pawn, 0);
	Pawn->Interact();
	TestEqual(TEXT("E cycles the first slot"), Pawn->GetStatus(),
		FString(TEXT("W-001 material option 2 of 2 (slot 1 of 2)")));
	Pawn->NextSlot();
	TestEqual(TEXT("Q picks the next"), Pawn->GetStatus(),
		FString(TEXT("W-001 lighting option 1 of 3 (slot 2 of 2)")));
	Pawn->Interact();
	TestEqual(TEXT("and E cycles it"), Selections(),
		Expected(TEXT("m2"), TEXT("l2"), TEXT("m3"), TEXT("v2"), TEXT("m5"), TEXT("m1")));

	Face(*Pawn, 30);
	Pawn->Interact();
	TestEqual(TEXT("another element"), Pawn->GetStatus(), FString(TEXT("EQ-002 material option 2 of 2")));

	// Looking away from everything.
	Pawn->Stand(FVector(20, 300, 100), 0, 90);
	const FString Before = Selections();
	Pawn->Interact();
	TestEqual(TEXT("nothing to cycle"), Selections(), Before);
	TestEqual(TEXT("and nothing said"), Pawn->GetStatus(), FString());

	UInputComponent* Input = NewObject<UInputComponent>(Pawn);
	Pawn->SetupPlayerInputComponent(Input);
	for (const FKey& Key : { EKeys::E, EKeys::Q, EKeys::R, EKeys::P, EKeys::One, EKeys::Nine })
	{
		TestTrue(*FString::Printf(TEXT("%s is bound"), *Key.ToString()),
			Input->KeyBindings.ContainsByPredicate(
				[&](const FInputKeyBinding& Binding) { return Binding.Chord.Key == Key; }));
	}

	FScreenshotRequest::Reset();
	Pawn->TakeScreenshot();
	TestTrue(TEXT("screenshot asked for"), FScreenshotRequest::IsScreenshotRequested());
	FScreenshotRequest::Reset();
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReloadTest, "ArchViz.Reload", InteractionFlags)

bool FArchVizReloadTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("null")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	FString Status;
	Viewer->Cycle(TEXT("s2"), Status);

	// The package changes on disk: the wall moves, the door goes.
	if (!TestTrue(TEXT("rewritten"), WriteScene(Scene(40, TEXT("m2"), false, TEXT("null")))))
	{
		return false;
	}
	Pawn->ReloadScene();
	AActor* Wall = Viewer->Loaded().Actors.FindRef(TEXT("wall"));
	if (!TestNotNull(TEXT("wall after reload"), Wall))
	{
		return false;
	}
	TestEqual(TEXT("moved"), Wall->GetActorLocation(), FVector(4000, 0, 0), 1e-4f);
	TestEqual(TEXT("one wall"), Test.Tagged(TEXT("wall")), 1);
	TestEqual(TEXT("no door"), Test.Tagged(TEXT("door")), 0);
	TestTrue(TEXT("the document's selection shows"), Colored(*Viewer, TEXT("wall"), TEXT("m2")));
	Viewer->Cycle(TEXT("s1"), Status);
	// The lighting chosen before the reload is kept (T-666).
	TestEqual(TEXT("the file holds what shows"), Selections(),
		Expected(TEXT("m1"), TEXT("l2"), TEXT("m3"), TEXT("v2"), TEXT("m5"), TEXT("m2")));

	// A package that cannot be read leaves the scene alone.
	if (!TestTrue(TEXT("broken"), WriteScene(TEXT("{"))))
	{
		return false;
	}
	Pawn->ReloadScene();
	TestTrue(TEXT("says why"), Pawn->GetStatus().Contains(TEXT("scene.json")));
	TestEqual(TEXT("the wall stays"), Test.Tagged(TEXT("wall")), 1);
	TestTrue(TEXT("still cycles"), Viewer->Cycle(TEXT("s1"), Status));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizBookmarksTest, "ArchViz.Bookmarks", InteractionFlags)

bool FArchVizBookmarksTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Scene(0, TEXT("m1"), true, TEXT("\"b1\"")))) ||
		!Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	Pawn->GoToStart();
	TestEqual(TEXT("walk start"), Pawn->EyeLocation(), FVector(500, -600, 260), 1e-2f);

	// "Entry" is first by name; heading 90 degrees is north, UE -y.
	TestTrue(TEXT("first"), Pawn->GoToBookmark(1));
	TestEqual(TEXT("eye"), Pawn->EyeLocation(), FVector(100, -200, 270), 1e-2f);
	TestEqual(TEXT("facing north"), Pawn->GetActorForwardVector(), FVector(0, -1, 0), 1e-4f);
	TestTrue(TEXT("second"), Pawn->GoToBookmark(2));
	TestFalse(TEXT("no third"), Pawn->GoToBookmark(3));

	// Without a walk start: the origin, at the catalog eye height of 5'-4".
	if (!TestTrue(TEXT("rewritten"), WriteScene(Scene(0, TEXT("m1"), true, TEXT("null")))))
	{
		return false;
	}
	Pawn->ReloadScene();
	Pawn->GoToStart();
	TestEqual(TEXT("origin"), Pawn->EyeLocation(), FVector(0, 0, 162.56), 1e-2f);

	// The CLI's own package (T-639), from a document built with its commands;
	// `cargo test -p archviz-cli` checks it byte for byte.
	const TSharedPtr<IPlugin> Plugin = IPluginManager::Get().FindPlugin(TEXT("ArchVizBridge"));
	FString Fixture;
	for (const TCHAR* Up : { TEXT("../../fixtures"), TEXT("../../../../fixtures") })
	{
		FString Candidate = FPaths::ConvertRelativePathToFull(
			(Plugin ? Plugin->GetBaseDir() : FString()) / Up / TEXT("bookmarks/package"));
		FPaths::CollapseRelativeDirectories(Candidate);
		if (FPaths::FileExists(Candidate / TEXT("scene.json")))
		{
			Fixture = Candidate;
			break;
		}
	}
	FString Error;
	const bool bOpened = !Fixture.IsEmpty() && Viewer->Open(Fixture, Error);
	if (!TestTrue(*FString::Printf(TEXT("the CLI's package opens: %s"), *Error), bOpened))
	{
		return false;
	}
	// The walk starts at "Entry", second by name: (40, 80) in on a storey
	// 120 in up, the default eye height of 64 in, facing north.
	Pawn->GoToStart();
	TestEqual(TEXT("its walk start"), Pawn->EyeLocation(), FVector(101.6, -203.2, 467.36), 1e-2f);
	TestEqual(TEXT("faces north"), Pawn->GetActorForwardVector(), FVector(0, -1, 0), 1e-4f);
	// "Desk" at (100, 200) in, a stated eye height of 60 in, facing west.
	TestTrue(TEXT("Desk"), Pawn->GoToBookmark(1));
	TestEqual(TEXT("its eye"), Pawn->EyeLocation(), FVector(254, -508, 457.2), 1e-2f);
	TestEqual(TEXT("faces west"), Pawn->GetActorForwardVector(), FVector(-1, 0, 0), 1e-4f);
	TestTrue(TEXT("Entry"), Pawn->GoToBookmark(2));
	TestFalse(TEXT("the deleted one is gone"), Pawn->GoToBookmark(3));
	return true;
}

#endif
