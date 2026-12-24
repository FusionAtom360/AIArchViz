// SPDX-License-Identifier: MIT
// Color temperature on E (T-562; spec 12.3; DEC-85): each value reaches the
// light, the lens and selections.json, a group changes together, and it wins
// over a lighting preset's kelvin.
//
// It reads the room of `-ArchVizColorRoom=<dir>`, which
// `cargo test -p archviz-xtask -- --ignored ue_automation` writes: eight cans
// EQ-101 to EQ-108 (3000 K) and two strips EQ-109 and EQ-110 (4000 K), and a
// lighting slot with "Full" and "Dim warm". Without it the test does nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "Components/LightComponent.h"
#include "GameFramework/PlayerController.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	const int32 Kelvins[] = { 2700, 3000, 3500, 4000, 5000 };

	FString IdOf(const ArchViz::FScene& Scene, int32 Label)
	{
		const FString Name = FString::Printf(TEXT("EQ-%d"), Label);
		const ArchViz::FElement* Found =
			Scene.Elements.FindByPredicate([&](const ArchViz::FElement& E) { return E.Label == Name; });
		return Found ? Found->Id : FString();
	}

	const ArchViz::FVariantSlot* SlotOf(const ArchViz::FScene& Scene, const FString& Owner, const TCHAR* Kind)
	{
		return Scene.VariantSlots.FindByPredicate(
			[&](const ArchViz::FVariantSlot& S) { return S.Owner == Owner && S.Kind == Kind; });
	}

	/** The kelvin the light and its lens both show, or -1 when they differ. */
	int32 Shown(const ArchViz::FLoadResult& Loaded, int32 Label)
	{
		const FString Id = IdOf(Loaded.Scene, Label);
		const ULightComponent* Light = Loaded.Lights.FindRef(Id);
		const ArchViz::FGlow* Glow = Loaded.Glows.Find(Id);
		if (!Light || !Glow || Glow->Materials.IsEmpty())
		{
			return -1;
		}
		FLinearColor Color;
		Glow->Materials[0]->GetVectorParameterValue(FName(TEXT("Emissive")), Color);
		return Color.Equals(FLinearColor::MakeFromColorTemperature(Light->Temperature), 1e-3f)
			? FMath::RoundToInt32(Light->Temperature)
			: -1;
	}

	/** The kelvin of the option selections.json in `Room` gives the fixture's slot, or -1. */
	int32 Written(const ArchViz::FScene& Scene, const FString& Room, int32 Label)
	{
		const ArchViz::FVariantSlot* Slot = SlotOf(Scene, IdOf(Scene, Label), TEXT("color_temperature"));
		FString Text;
		if (!Slot || !FFileHelper::LoadFileToString(Text, *(Room / TEXT("selections.json"))))
		{
			return -1;
		}
		for (const TPair<FString, int32>& Option : Slot->Kelvins)
		{
			if (Text.Contains(FString::Printf(TEXT("{\"slot\":\"%s\",\"selected\":\"%s\"}"), *Slot->Id, *Option.Key)))
			{
				return Option.Value;
			}
		}
		return -1;
	}

	float Lumens(const ArchViz::FLoadResult& Loaded, int32 Label)
	{
		const ULightComponent* Light = Loaded.Lights.FindRef(IdOf(Loaded.Scene, Label));
		return Light ? Light->Intensity : -1;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizColorTemperatureTest, "ArchViz.ColorTemperature", InteractionFlags)

bool FArchVizColorTemperatureTest::RunTest(const FString&)
{
	FString Room;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizColorRoom="), Room))
	{
		AddInfo(TEXT("skipped: no room (see ue_automation)"));
		return true;
	}
	IFileManager::Get().Delete(*(Room / TEXT("selections.json")));
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(Room, Error)))
	{
		return false;
	}
	const ArchViz::FLoadResult& Loaded = Viewer->Loaded();
	for (int32 Label = 101; Label <= 110; ++Label)
	{
		TestEqual(*FString::Printf(TEXT("EQ-%d as the document has it"), Label), Shown(Loaded, Label),
			Label < 109 ? 3000 : 4000);
	}

	const ArchViz::FVariantSlot* Can = SlotOf(Loaded.Scene, IdOf(Loaded.Scene, 101), TEXT("color_temperature"));
	const ArchViz::FVariantSlot* Strip = SlotOf(Loaded.Scene, IdOf(Loaded.Scene, 109), TEXT("color_temperature"));
	if (!TestNotNull(TEXT("a can's slot"), Can) || !TestNotNull(TEXT("a strip's slot"), Strip))
	{
		return false;
	}
	const FString CanSlot = Can->Id, StripSlot = Strip->Id;
	TestEqual(TEXT("the prompt on a fixture"), Viewer->Prompt(CanSlot).Label, FString(TEXT("Color temperature")));
	TestEqual(TEXT("with its value"), Viewer->Prompt(CanSlot).Value, FString(TEXT("3000 K")));
	TestEqual(TEXT("the can is reached through itself"), Viewer->SlotsOf(IdOf(Loaded.Scene, 101)),
		TArray<FString>({ CanSlot }));

	// Every option, from 3000 K on round to it again, for all eight cans.
	for (const int32 Step : { 2, 3, 4, 0, 1 })
	{
		const int32 Want = Kelvins[Step];
		FString Status;
		TestTrue(TEXT("cycles the cans"), Viewer->Cycle(CanSlot, Status));
		TestEqual(TEXT("the line"), Status, FString::Printf(TEXT("Color temperature %d K, 8 lights"), Want));
		for (int32 Label = 101; Label <= 108; ++Label)
		{
			const FString What = FString::Printf(TEXT("EQ-%d at %d K"), Label, Want);
			TestEqual(*(What + TEXT(": light and lens")), Shown(Loaded, Label), Want);
			TestEqual(*(What + TEXT(": selections.json")), Written(Loaded.Scene, Room, Label), Want);
		}
		TestEqual(TEXT("the strips keep theirs"), Shown(Loaded, 109), 4000);
	}

	// The fluorescent strips, through every option.
	for (const int32 Step : { 4, 0, 1, 2, 3 })
	{
		const int32 Want = Kelvins[Step];
		FString Status;
		TestTrue(TEXT("cycles the strips"), Viewer->Cycle(StripSlot, Status));
		TestEqual(TEXT("the line"), Status, FString::Printf(TEXT("Color temperature %d K, 2 lights"), Want));
		for (int32 Label = 109; Label <= 110; ++Label)
		{
			TestEqual(TEXT("strip light and lens"), Shown(Loaded, Label), Want);
			TestEqual(TEXT("strip selections.json"), Written(Loaded.Scene, Room, Label), Want);
		}
	}

	// Shift+E: the one looked at alone.
	FString Status;
	TestTrue(TEXT("cycles one can"), Viewer->Cycle(CanSlot, Status, true));
	TestEqual(TEXT("the line for one"), Status, FString(TEXT("Color temperature 3500 K, 1 light")));
	TestEqual(TEXT("that can"), Shown(Loaded, 101), 3500);
	TestEqual(TEXT("its selection"), Written(Loaded.Scene, Room, 101), 3500);
	TestEqual(TEXT("the next can"), Shown(Loaded, 102), 3000);
	TestEqual(TEXT("its selection stays"), Written(Loaded.Scene, Room, 102), 3000);

	// A lighting preset sets lumens; the chosen color stays.
	const float Full = Lumens(Loaded, 101);
	const ArchViz::FVariantSlot* Lighting = Loaded.Scene.VariantSlots.FindByPredicate(
		[](const ArchViz::FVariantSlot& S) { return S.Kind == TEXT("lighting"); });
	if (!TestNotNull(TEXT("the lighting slot"), Lighting))
	{
		return false;
	}
	const FString LightingSlot = Lighting->Id;
	TestEqual(TEXT("a lighting slot names its preset"), Viewer->Prompt(LightingSlot).Value, FString(TEXT("Full")));
	TestTrue(TEXT("dims"), Viewer->Cycle(LightingSlot, Status));
	TestEqual(TEXT("the preset's lumens"), Lumens(Loaded, 101), Full * 0.4f, 0.01f);
	TestEqual(TEXT("the chosen color over the preset's 2700 K"), Shown(Loaded, 101), 3500);
	TestEqual(TEXT("and for the others"), Shown(Loaded, 102), 3000);
	TestEqual(TEXT("and for the strips"), Shown(Loaded, 109), 4000);
	// E while dimmed keeps the preset's lumens.
	TestTrue(TEXT("cycles while dimmed"), Viewer->Cycle(CanSlot, Status));
	TestEqual(TEXT("still dimmed"), Lumens(Loaded, 102), Full * 0.4f, 0.01f);
	TestEqual(TEXT("the group follows the one looked at"), Shown(Loaded, 102), 4000);
	TestTrue(TEXT("back to full"), Viewer->Cycle(LightingSlot, Status));
	TestEqual(TEXT("full again"), Lumens(Loaded, 102), Full, 0.01f);
	TestEqual(TEXT("color kept"), Shown(Loaded, 102), 4000);

	// The pawn says so while it looks at a fixture, from below it.
	AArchVizPawn* Pawn = Test.Pawn(Viewer);
	const ULightComponent* Light = Loaded.Lights.FindRef(IdOf(Loaded.Scene, 101));
	const FVector Under = Light->GetComponentLocation();
	Pawn->Stand(FVector(Under.X, Under.Y, Under.Z - 100), Under.Z - 260, 0);
	Pawn->UpdatePrompt();
	TestEqual(TEXT("nothing offered looking level"), Pawn->GetPrompt().Label, FString());
	// The view's pitch is the controller's; the pawn itself only turns.
	APlayerController* Player = Test.World->SpawnActor<APlayerController>();
	Player->Possess(Pawn);
	Player->SetControlRotation(FRotator(89.9, 0, 0));
	Pawn->UpdatePrompt();
	TestEqual(TEXT("the prompt looking up"), Pawn->GetPrompt().Label, FString(TEXT("Color temperature")));
	Pawn->Interact();
	TestEqual(TEXT("E"), Pawn->GetStatus(), FString(TEXT("Color temperature 5000 K, 8 lights")));
	return true;
}

#endif
