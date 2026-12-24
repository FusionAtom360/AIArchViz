// SPDX-License-Identifier: MIT
// The reticle, the prompt and the line of the walking view (T-600, mockups 20
// to 22): what the pawn says; ArchVizHudProbeTests.cpp pictures it.

#include "ArchVizInteractionHelpers.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "Components/InputComponent.h"

namespace
{
	using namespace ArchViz::Tests::Interaction;
	using ArchViz::EReticle;

	/**
	 * An element with no slot, one of each kind of slot, one with two and one
	 * whose only slot has a single option, 10 m apart; or all of them with no
	 * slot at all.
	 */
	FString HudScene(bool bSlots)
	{
		TArray<FString> Elements;
		int32 X = 0;
		for (const TCHAR* Id : { TEXT("bare"), TEXT("wall"), TEXT("eq"), TEXT("floor"), TEXT("can"), TEXT("two"),
				 TEXT("one") })
		{
			Elements.Add(Element(Id, X, TEXT("\"kind\":\"wall\"")));
			X += 10;
		}
		TArray<FString> Slots = {
			Slot(TEXT("s1"), TEXT("wall"), TEXT("material"), TEXT("\"m1\",\"m2\",\"m3\""), TEXT("m2")),
			Slot(TEXT("s2"), TEXT("eq"), TEXT("model"), TEXT("\"v1\",\"v2\""), TEXT("v1")),
			Slot(TEXT("s3"), TEXT("floor"), TEXT("lighting"), TEXT("\"l1\",\"l2\""), TEXT("l1")),
			TEXT("{\"id\":\"s4\",\"owner\":\"can\",\"kind\":\"color_temperature\",\"options\":[\"k1\",\"k2\"],")
				TEXT("\"selected\":\"k1\",\"kelvins\":{\"k1\":3000,\"k2\":4000},\"group\":[\"can\"]}"),
			Slot(TEXT("s5"), TEXT("two"), TEXT("material"), TEXT("\"m1\",\"m2\""), TEXT("m1")),
			Slot(TEXT("s6"), TEXT("two"), TEXT("lighting"), TEXT("\"l1\",\"l2\""), TEXT("l2")),
			Slot(TEXT("s7"), TEXT("one"), TEXT("material"), TEXT("\"m1\""), TEXT("m1")),
		};
		if (!bSlots)
		{
			Slots.Empty();
		}
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"Test\"},")
			TEXT("\"storeys\":[{\"id\":\"ground\",\"elevation\":0}],\"fiducials\":[],")
			TEXT("\"elements\":[%s],\"variant_slots\":[%s],")
			TEXT("\"lighting_presets\":[{\"id\":\"l1\",\"name\":\"Lamps on\",\"entries\":[]},")
			TEXT("{\"id\":\"l2\",\"name\":\"Lamps off\",\"entries\":[]}]}"),
			*FString::Join(Elements, TEXT(",")), *FString::Join(Slots, TEXT(",")));
	}

	/** Stands before the element `X` meters east and reads what is offered. */
	void LookAt(AArchVizPawn& Pawn, int32 X)
	{
		Face(Pawn, X);
		Pawn.UpdatePrompt();
	}

	void Offers(FAutomationTestBase& Test, const AArchVizPawn& Pawn, const TCHAR* What, const TCHAR* Label,
		const TCHAR* Value, const TCHAR* Which = TEXT(""))
	{
		const FString Name(What);
		Test.TestTrue(*(Name + TEXT(": the reticle")),
			Pawn.Reticle() == (*Label ? EReticle::Solid : EReticle::Open));
		Test.TestEqual(*(Name + TEXT(": what")), Pawn.GetPrompt().Label, FString(Label));
		Test.TestEqual(*(Name + TEXT(": its value")), Pawn.GetPrompt().Value, FString(Value));
		Test.TestEqual(*(Name + TEXT(": of how many")), Pawn.GetPrompt().Which, FString(Which));
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizReticleTest, "ArchViz.Reticle", InteractionFlags)

bool FArchVizReticleTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(HudScene(true))) || !Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	LookAt(*Pawn, 0);
	Offers(*this, *Pawn, TEXT("no slot"), TEXT(""), TEXT(""));
	LookAt(*Pawn, 10);
	Offers(*this, *Pawn, TEXT("material"), TEXT("Material"), TEXT("option 2 of 3"));
	Pawn->Interact();
	Offers(*this, *Pawn, TEXT("material after E"), TEXT("Material"), TEXT("option 3 of 3"));
	LookAt(*Pawn, 20);
	Offers(*this, *Pawn, TEXT("model"), TEXT("Model"), TEXT("option 1 of 2"));
	LookAt(*Pawn, 30);
	Offers(*this, *Pawn, TEXT("lighting"), TEXT("Lighting"), TEXT("Lamps on"));
	LookAt(*Pawn, 40);
	Offers(*this, *Pawn, TEXT("color temperature"), TEXT("Color temperature"), TEXT("3000 K"));
	Pawn->Interact();
	Offers(*this, *Pawn, TEXT("color temperature after E"), TEXT("Color temperature"), TEXT("4000 K"));
	LookAt(*Pawn, 50);
	Offers(*this, *Pawn, TEXT("two slots"), TEXT("Material"), TEXT("option 1 of 2"), TEXT("1 of 2"));
	Pawn->NextSlot();
	Offers(*this, *Pawn, TEXT("after Q"), TEXT("Lighting"), TEXT("Lamps off"), TEXT("2 of 2"));
	LookAt(*Pawn, 60);
	Offers(*this, *Pawn, TEXT("one option"), TEXT(""), TEXT(""));
	Pawn->Interact();
	TestEqual(TEXT("E changes nothing there"), Pawn->GetStatus(), FString());

	// Away from everything.
	Pawn->Stand(FVector(20, 300, 100), 0, 90);
	Pawn->UpdatePrompt();
	Offers(*this, *Pawn, TEXT("nothing"), TEXT(""), TEXT(""));

	// T turns the sun: nothing at the center, and the ring again after.
	LookAt(*Pawn, 10);
	Pawn->UpdateSunLine(true, 0.1f);
	TestTrue(TEXT("hidden while T is held"), Pawn->Reticle() == EReticle::Hidden);
	Pawn->UpdateSunLine(false, 0.1f);
	TestTrue(TEXT("back when T is let go"), Pawn->Reticle() == EReticle::Solid);

	// A scene with nothing to change.
	if (!TestTrue(TEXT("rewritten"), WriteScene(HudScene(false))))
	{
		return false;
	}
	Pawn->ReloadScene();
	LookAt(*Pawn, 10);
	Offers(*this, *Pawn, TEXT("no slots at all"), TEXT(""), TEXT(""));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizStatusLineTest, "ArchViz.StatusLine", InteractionFlags)

bool FArchVizStatusLineTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(HudScene(true))) || !Open(*this, *Viewer))
	{
		return false;
	}
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	const auto Says = [&](const TCHAR* What, const FString& Text, bool bError) {
		TestEqual(What, Pawn->Line().Text, Text);
		TestEqual(*(FString(What) + TEXT(": red")), Pawn->Line().bError, bError);
	};

	// Three seconds.
	LookAt(*Pawn, 40);
	Pawn->Interact();
	const FString Lit = TEXT("Color temperature 4000 K, 1 light");
	Says(TEXT("after E"), Lit, false);
	Pawn->UpdateLine(2.9f);
	Says(TEXT("still after 2.9 s"), Lit, false);
	Pawn->UpdateLine(0.2f);
	Says(TEXT("gone after 3 s"), FString(), false);

	// An error stays until the next key.
	const FString Aside = PackageDir() / TEXT("selections.json.tmp");
	if (!TestTrue(TEXT("in the way"), IFileManager::Get().MakeDirectory(*Aside)))
	{
		return false;
	}
	Pawn->Interact();
	// Named as Windows names it (mockup 22).
	FString Named = PackageDir() / TEXT("selections.json");
	FPaths::MakePlatformFilename(Named);
	const FString Unwritten = FString::Printf(TEXT("cannot write %s"), *Named);
	Pawn->UpdateLine(100);
	Says(TEXT("not written"), Unwritten, true);
	Pawn->NextSlot();
	TestFalse(TEXT("Q takes the error away"), Pawn->Line().bError);
	const TPair<const TCHAR*, TFunction<void()>> Keys[] = {
		{ TEXT("a number without a viewpoint"), [&]() { Pawn->GoToBookmark(9); } },
		{ TEXT("P"), [&]() { Pawn->TakeScreenshot(); } },
		{ TEXT("T"), [&]() { Pawn->UpdateSunLine(true, 0.1f); } },
	};
	for (const auto& Key : Keys)
	{
		Pawn->Interact();
		Says(TEXT("not written again"), Unwritten, true);
		Key.Value();
		TestFalse(*FString::Printf(TEXT("%s takes the error away"), Key.Key), Pawn->Line().bError);
	}
	FScreenshotRequest::Reset();
	IFileManager::Get().DeleteDirectory(*Aside, false, true);

	// The sun's line takes the same place, while T is held and two seconds on.
	const FString Sun = Pawn->GetSunLine();
	Says(TEXT("the sun's line"), Sun, false);
	TestTrue(TEXT("it is the sun's"), Sun.StartsWith(TEXT("Sun: bearing")));
	Pawn->UpdateSunLine(false, 1.9f);
	Says(TEXT("just let go"), Sun, false);
	Pawn->UpdateSunLine(false, 0.2f);
	Says(TEXT("two seconds on"), FString(), false);

	// A key within those two seconds takes its place.
	Pawn->UpdateSunLine(true, 0.1f);
	Pawn->UpdateSunLine(false, 0.1f);
	Pawn->Interact();
	Says(TEXT("E after T"), FString(TEXT("Color temperature 3000 K, 1 light")), false);

	// A failed reload is red and stays.
	if (!TestTrue(TEXT("broken"), WriteScene(TEXT("{"))))
	{
		return false;
	}
	Pawn->ReloadScene();
	Pawn->UpdateLine(100);
	TestTrue(TEXT("not reloaded"), Pawn->Line().Text.StartsWith(TEXT("not reloaded: ")));
	TestTrue(TEXT("in red"), Pawn->Line().bError);
	return true;
}

#endif
