// SPDX-License-Identifier: MIT
// Lighting presets (T-518; spec 12.3, 12.4; Q-147): cycling a lighting slot
// sets the lights of the selected preset, and selections.json says which.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "Components/LightComponent.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	/**
	 * A room's floor and ceiling, two lights of their own values (l1: 500 lm
	 * at 2700 K, l2: 600 lm at 3000 K) and three presets on a lighting slot
	 * of the room: p1 sets both lights (l2 off), p2 sets only l1, p3 sets
	 * l2 and leaves l1 alone.
	 */
	FString LightingScene(const TCHAR* Selected)
	{
		const FString Elements = Element(TEXT("floor"), 0, TEXT("\"kind\":\"slab\"")) + TEXT(",") +
			Element(TEXT("ceiling"), 10, TEXT("\"kind\":\"ceiling\""));
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
			TEXT("\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"Test\"},")
			TEXT("\"storeys\":[{\"id\":\"ground\",\"elevation\":0}],\"fiducials\":[],")
			TEXT("\"elements\":[%s],")
			TEXT("\"variant_slots\":[{\"id\":\"s1\",\"owner\":\"room\",\"kind\":\"lighting\",")
			TEXT("\"options\":[\"p1\",\"p2\",\"p3\"],\"selected\":\"%s\",\"reach\":[\"ceiling\",\"floor\"]}],")
			TEXT("\"lighting_presets\":[")
			TEXT("{\"id\":\"p1\",\"name\":\"Evening\",\"entries\":[")
			TEXT("{\"fixture\":\"l1\",\"lumens\":300,\"kelvin\":2200,\"on\":true},")
			TEXT("{\"fixture\":\"l2\",\"lumens\":0,\"kelvin\":2700,\"on\":false}]},")
			TEXT("{\"id\":\"p2\",\"name\":\"Bright\",\"entries\":[")
			TEXT("{\"fixture\":\"l1\",\"lumens\":900,\"kelvin\":4000,\"on\":true}]},")
			TEXT("{\"id\":\"p3\",\"name\":\"Lamp\",\"entries\":[")
			TEXT("{\"fixture\":\"l2\",\"lumens\":150,\"kelvin\":2400,\"on\":true}]}],")
			TEXT("\"lights\":[")
			TEXT("{\"id\":\"l1\",\"kind\":\"spot\",\"lumens\":500,\"kelvin\":2700,\"ies\":null,")
			TEXT("\"position\":[0,0,2000000000],\"direction\":\"down\"},")
			TEXT("{\"id\":\"l2\",\"kind\":\"point\",\"lumens\":600,\"kelvin\":3000,\"ies\":null,")
			TEXT("\"position\":[1000000000,0,2000000000],\"direction\":null}],")
			TEXT("\"camera_bookmarks\":[],\"default_walk_start\":null}"),
			*Elements, Selected);
	}

	FString Expected(const TCHAR* Selected)
	{
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"project\":\"p\",\"selections\":[{\"slot\":\"s1\",\"selected\":\"%s\",\"document\":\"p1\"}]}"),
			Selected);
	}

	/** Whether a light shows these values, to a hundredth of a lumen and a kelvin. */
	bool Shows(const AArchVizViewer& Viewer, const TCHAR* Id, double Lumens, double Kelvin, bool bOn)
	{
		const ULightComponent* Light = Viewer.Loaded().Lights.FindRef(Id);
		return Light && FMath::IsNearlyEqual(Light->Intensity, static_cast<float>(Lumens), 0.01f) &&
			FMath::IsNearlyEqual(Light->Temperature, static_cast<float>(Kelvin), 0.01f) &&
			Light->bUseTemperature && Light->IsVisible() == bOn;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLightingPresetsTest, "ArchViz.LightingPresets", InteractionFlags)

bool FArchVizLightingPresetsTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(LightingScene(TEXT("p1")))) || !Open(*this, *Viewer))
	{
		return false;
	}

	// The document's selection shows from load, and nothing is written yet.
	TestTrue(TEXT("p1 sets l1"), Shows(*Viewer, TEXT("l1"), 300, 2200, true));
	TestTrue(TEXT("p1 turns l2 off"), Shows(*Viewer, TEXT("l2"), 0, 2700, false));
	TestEqual(TEXT("nothing written by a load"), Selections(), FString());

	// The slot is reached through the room's floor and ceiling, and not through a light.
	TestEqual(TEXT("floor"), Viewer->SlotsOf(TEXT("floor")), TArray<FString>({ TEXT("s1") }));
	TestEqual(TEXT("ceiling"), Viewer->SlotsOf(TEXT("ceiling")), TArray<FString>({ TEXT("s1") }));
	TestEqual(TEXT("no other element"), Viewer->SlotsOf(TEXT("room")), TArray<FString>());

	FString Status;
	TestTrue(TEXT("cycles to p2"), Viewer->Cycle(TEXT("s1"), Status));
	TestTrue(TEXT("p2 sets l1"), Shows(*Viewer, TEXT("l1"), 900, 4000, true));
	TestTrue(TEXT("p2 does not list l2: its own values come back"), Shows(*Viewer, TEXT("l2"), 600, 3000, true));
	TestEqual(TEXT("selections.json after p2"), Selections(), Expected(TEXT("p2")));
	TestEqual(TEXT("the line names the preset"), Viewer->Describe(TEXT("s1"), TEXT("floor")),
		FString(TEXT("slab lighting option 2 of 3: Bright")));

	TestTrue(TEXT("cycles to p3"), Viewer->Cycle(TEXT("s1"), Status));
	TestTrue(TEXT("p3 does not list l1: its own values come back"), Shows(*Viewer, TEXT("l1"), 500, 2700, true));
	TestTrue(TEXT("p3 sets l2"), Shows(*Viewer, TEXT("l2"), 150, 2400, true));
	TestEqual(TEXT("selections.json after p3"), Selections(), Expected(TEXT("p3")));

	TestTrue(TEXT("wraps to p1"), Viewer->Cycle(TEXT("s1"), Status));
	TestTrue(TEXT("p1 sets l1 again"), Shows(*Viewer, TEXT("l1"), 300, 2200, true));
	TestTrue(TEXT("p1 turns l2 off again"), Shows(*Viewer, TEXT("l2"), 0, 2700, false));
	TestEqual(TEXT("selections.json after the wrap"), Selections(), Expected(TEXT("p1")));

	// A reload shows what the document says, not what was cycled to.
	Viewer->Cycle(TEXT("s1"), Status);
	if (!TestTrue(TEXT("rewritten"), WriteScene(LightingScene(TEXT("p3")))))
	{
		return false;
	}
	FString Error;
	TestTrue(TEXT("reloads"), Viewer->Reload(Error));
	TestTrue(TEXT("the document's p3 shows: l1 its own"), Shows(*Viewer, TEXT("l1"), 500, 2700, true));
	TestTrue(TEXT("the document's p3 shows: l2 set"), Shows(*Viewer, TEXT("l2"), 150, 2400, true));
	return true;
}

#endif
