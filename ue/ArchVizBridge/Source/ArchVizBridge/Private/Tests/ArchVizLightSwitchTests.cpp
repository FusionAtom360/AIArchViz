// SPDX-License-Identifier: MIT
// E on a ceiling switches its lights (T-625; spec 12.3): no lighting preset is
// needed, and nothing is written.
//
// The first test writes its own package. The others read the rooms of
// `-ArchVizRoofRoom` and `-ArchVizFixtureRoom`, which
// `cargo test -p archviz-xtask -- --ignored ue_automation` writes; without
// them they do nothing.

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizInteractionHelpers.h"
#include "Components/LightComponent.h"
#include "Dom/JsonObject.h"
#include "GameFramework/PlayerController.h"
#include "HAL/PlatformFileManager.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "Serialization/JsonSerializer.h"

using namespace ArchViz::Tests::Interaction;

namespace
{
	constexpr long long Meter = 1000000000;

	/** A ceiling or roof over x from `X0` to `X1` m and y from 0 to 10 m, `Z` m up. */
	FString Surface(const TCHAR* Id, const TCHAR* Kind, int32 X0, int32 X1, int32 Z)
	{
		const long long A = X0 * Meter, B = X1 * Meter, C = 10 * Meter;
		return Element(Id, 0,
			*FString::Printf(TEXT("\"kind\":\"%s\",\"collision\":[{\"outline\":[[%lld,0],[%lld,0],[%lld,%lld],[%lld,%lld]],")
								 TEXT("\"z_min\":%lld,\"z_max\":%lld}]"),
				Kind, A, B, B, C, A, C, Z * Meter, Z * Meter + Meter / 10));
	}

	FString Fitting(const TCHAR* Id, bool bCatalog)
	{
		return Element(Id, 0, bCatalog ? TEXT("\"kind\":\"occurrence\",\"casts_shadow\":false") : TEXT("\"kind\":\"occurrence\""));
	}

	FString Lamp(const TCHAR* Id, double X, double Z)
	{
		return FString::Printf(
			TEXT("{\"id\":\"%s\",\"kind\":\"point\",\"lumens\":800,\"kelvin\":3000,\"position\":[%lld,%lld,%lld]}"),
			Id, static_cast<long long>(X * Meter), 5 * Meter, static_cast<long long>(Z * Meter));
	}

	/**
	 * Under a roof at 4 m over x 0 to 30 m: a bare ceiling "c1" with a can, a
	 * hung strip and a desk lamp under it, a ceiling "c2" with a lighting slot
	 * and a can, and a can under the roof alone. A slab reaches no preset.
	 */
	FString Room()
	{
		const TArray<FString> Elements = {
			Surface(TEXT("c1"), TEXT("ceiling"), 0, 10, 3),
			Surface(TEXT("c2"), TEXT("ceiling"), 10, 20, 3),
			Surface(TEXT("roof"), TEXT("roof"), 0, 30, 4),
			Surface(TEXT("floor"), TEXT("slab"), 0, 30, 0),
			Fitting(TEXT("can"), true),
			Fitting(TEXT("strip"), true),
			Fitting(TEXT("desk"), false),
			Fitting(TEXT("preset"), true),
			Fitting(TEXT("bare"), true),
		};
		const TArray<FString> Lights = {
			Lamp(TEXT("can"), 2, 3),
			Lamp(TEXT("strip"), 4, 2.6),
			Lamp(TEXT("desk"), 6, 1),
			Lamp(TEXT("preset"), 15, 3),
			Lamp(TEXT("bare"), 25, 3.9),
		};
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",")
			TEXT("\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"Test\"},")
			TEXT("\"storeys\":[{\"id\":\"ground\",\"elevation\":0}],")
			TEXT("\"fiducials\":[],\"elements\":[%s],\"lights\":[%s],")
			TEXT("\"variant_slots\":[{\"id\":\"s1\",\"owner\":\"space\",\"kind\":\"lighting\",")
			TEXT("\"options\":[\"l1\",\"l2\"],\"selected\":\"l1\",\"reach\":[\"c2\"]}]}"),
			*FString::Join(Elements, TEXT(",")), *FString::Join(Lights, TEXT(",")));
	}

	/** Whether the lights named are all on, or all off. */
	bool Are(const ArchViz::FLoadResult& Loaded, std::initializer_list<const TCHAR*> Ids, bool bOn)
	{
		for (const TCHAR* Id : Ids)
		{
			const ULightComponent* Light = Loaded.Lights.FindRef(Id);
			if (!Light || Light->IsVisible() != bOn)
			{
				return false;
			}
		}
		return true;
	}

	/** The lens or tubes of every light are lit, or all are dark. */
	bool Glowing(const ArchViz::FLoadResult& Loaded, const TArray<FString>& Ids, bool bOn)
	{
		for (const FString& Id : Ids)
		{
			const ArchViz::FGlow* Glow = Loaded.Glows.Find(Id);
			float Value = -1;
			if (!Glow || Glow->Materials.IsEmpty() ||
				!Glow->Materials[0]->GetScalarParameterValue(FName(TEXT("Luminance")), Value) || (Value > 0) != bOn)
			{
				return false;
			}
		}
		return true;
	}

	/** The ids of the elements of a kind. */
	TArray<FString> Of(const ArchViz::FScene& Scene, const TCHAR* Kind)
	{
		TArray<FString> Out;
		for (const ArchViz::FElement& Element : Scene.Elements)
		{
			if (Element.Kind == Kind)
			{
				Out.Add(Element.Id);
			}
		}
		return Out;
	}

	int32 Visible(const ArchViz::FLoadResult& Loaded)
	{
		int32 Out = 0;
		for (const TPair<FString, ULightComponent*>& Pair : Loaded.Lights)
		{
			Out += Pair.Value->IsVisible() ? 1 : 0;
		}
		return Out;
	}

	/** Stands a meter under the light and looks straight up. */
	AArchVizPawn* LookUp(const FPlayWorld& Test, AArchVizViewer* Viewer, const FVector& Under)
	{
		AArchVizPawn* Pawn = Test.Pawn(Viewer);
		Pawn->Stand(FVector(Under.X, Under.Y, Under.Z - 100), Under.Z - 260, 0);
		APlayerController* Player = Test.World->SpawnActor<APlayerController>();
		Player->Possess(Pawn);
		Player->SetControlRotation(FRotator(89.9, 0, 0));
		Pawn->UpdatePrompt();
		return Pawn;
	}
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLightSwitchTest, "ArchViz.LightSwitch", InteractionFlags)

bool FArchVizLightSwitchTest::RunTest(const FString&)
{
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	if (!TestTrue(TEXT("package"), WritePackage(Room())) || !Open(*this, *Viewer))
	{
		return false;
	}
	const ArchViz::FLoadResult& Loaded = Viewer->Loaded();
	TestTrue(TEXT("on from load"), Are(Loaded, { TEXT("can"), TEXT("strip"), TEXT("desk"), TEXT("preset"), TEXT("bare") }, true));
	TestEqual(TEXT("a bare ceiling offers its switch"), Viewer->SlotsOf(TEXT("c1")),
		TArray<FString>({ TEXT("lights:c1") }));
	TestEqual(TEXT("a ceiling with presets offers those"), Viewer->SlotsOf(TEXT("c2")), TArray<FString>({ TEXT("s1") }));
	TestEqual(TEXT("a floor offers nothing"), Viewer->SlotsOf(TEXT("floor")), TArray<FString>());
	TestEqual(TEXT("prompt"), Viewer->Prompt(TEXT("lights:c1")).Label, FString(TEXT("Lights")));
	TestEqual(TEXT("its value"), Viewer->Prompt(TEXT("lights:c1")).Value, FString(TEXT("on")));

	FString Status;
	TestTrue(TEXT("switches"), Viewer->Cycle(TEXT("lights:c1"), Status));
	TestTrue(TEXT("its fixtures go off"), Are(Loaded, { TEXT("can"), TEXT("strip") }, false));
	TestTrue(TEXT("the others stay"), Are(Loaded, { TEXT("desk"), TEXT("preset"), TEXT("bare") }, true));
	TestEqual(TEXT("off"), Viewer->Prompt(TEXT("lights:c1")).Value, FString(TEXT("off")));
	TestEqual(TEXT("says so"), Viewer->Describe(TEXT("lights:c1"), TEXT("c1")), FString(TEXT("Lights off")));

	// A roof has the lights that no ceiling is over.
	TestEqual(TEXT("the roof's switch"), Viewer->SlotsOf(TEXT("roof")), TArray<FString>({ TEXT("lights:roof") }));
	TestTrue(TEXT("switches the roof's"), Viewer->Cycle(TEXT("lights:roof"), Status));
	TestTrue(TEXT("that one goes off"), Are(Loaded, { TEXT("bare") }, false));
	TestTrue(TEXT("no other"), Are(Loaded, { TEXT("desk"), TEXT("preset") }, true));

	TestTrue(TEXT("switches back"), Viewer->Cycle(TEXT("lights:c1"), Status));
	TestTrue(TEXT("on again"), Are(Loaded, { TEXT("can"), TEXT("strip") }, true));
	TestEqual(TEXT("at its lumens"), Loaded.Lights.FindRef(TEXT("can"))->Intensity, 800.f);
	TestEqual(TEXT("nothing written"), Selections(), FString());

	// Not kept over a reload: the document has no switch.
	TestTrue(TEXT("off again"), Viewer->Cycle(TEXT("lights:c1"), Status));
	FString Error;
	TestTrue(TEXT("reloads"), Viewer->Reload(Error));
	TestTrue(TEXT("on after a reload"), Are(Viewer->Loaded(), { TEXT("can"), TEXT("strip"), TEXT("bare") }, true));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLightSwitchRoofTest, "ArchViz.LightSwitchRoof", InteractionFlags)

bool FArchVizLightSwitchRoofTest::RunTest(const FString&)
{
	FString Dir;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizRoofRoom="), Dir))
	{
		AddInfo(TEXT("skipped: no room (see ue_automation)"));
		return true;
	}
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(Dir, Error)))
	{
		return false;
	}
	const ArchViz::FLoadResult& Loaded = Viewer->Loaded();
	TestEqual(TEXT("no preset"), Loaded.Scene.LightingPresets.Num(), 0);
	TArray<FString> Ids;
	Loaded.Lights.GetKeys(Ids);
	TestTrue(TEXT("all glow"), Glowing(Loaded, Ids, true));
	// Three fixtures under one roof, four under the other.
	TArray<int32> Switched;
	int32 On = Visible(Loaded);
	TestEqual(TEXT("seven on"), On, 7);
	for (const FString& Roof : Of(Loaded.Scene, TEXT("roof")))
	{
		FString Status;
		TestTrue(TEXT("switches"), Viewer->Cycle(TEXT("lights:") + Roof, Status));
		Switched.Add(On - Visible(Loaded));
		On = Visible(Loaded);
	}
	Switched.Sort();
	TestEqual(TEXT("each roof its own"), Switched, TArray<int32>({ 3, 4 }));
	TestTrue(TEXT("all dark"), Glowing(Loaded, Ids, false));
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FArchVizLightSwitchCeilingTest, "ArchViz.LightSwitchCeiling", InteractionFlags)

bool FArchVizLightSwitchCeilingTest::RunTest(const FString&)
{
	FString Dir;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizFixtureRoom="), Dir))
	{
		AddInfo(TEXT("skipped: no room (see ue_automation)"));
		return true;
	}
	// The exported room, with its lighting slot and presets taken out.
	const FString Bare = FPaths::ProjectSavedDir() / TEXT("ArchVizLightSwitchRoom");
	IFileManager::Get().DeleteDirectory(*Bare, false, true);
	FString Text;
	TSharedPtr<FJsonObject> Scene;
	if (!TestTrue(TEXT("copied"),
			FPlatformFileManager::Get().GetPlatformFile().CopyDirectoryTree(*Bare, *Dir, true) &&
				FFileHelper::LoadFileToString(Text, *(Bare / TEXT("scene.json")))) ||
		!TestTrue(TEXT("parsed"), FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Text), Scene)))
	{
		return false;
	}
	Scene->RemoveField(TEXT("lighting_presets"));
	Scene->SetArrayField(TEXT("variant_slots"), {});
	Text.Reset();
	FJsonSerializer::Serialize(Scene.ToSharedRef(), TJsonWriterFactory<>::Create(&Text));
	if (!TestTrue(TEXT("written"),
			FFileHelper::SaveStringToFile(Text, *(Bare / TEXT("scene.json")),
				FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM) &&
				ArchViz::Tests::Seal(Bare)))
	{
		return false;
	}
	FPlayWorld Test;
	AArchVizViewer* Viewer = Test.Viewer();
	FString Error;
	if (!TestTrue(*FString::Printf(TEXT("opens: %s"), *Error), Viewer->Open(Bare, Error)))
	{
		return false;
	}
	const ArchViz::FLoadResult& Loaded = Viewer->Loaded();
	TArray<FString> Ids;
	Loaded.Lights.GetKeys(Ids);
	Ids.Sort();
	TestTrue(TEXT("on and glowing"), Visible(Loaded) == Ids.Num() && Glowing(Loaded, Ids, true));

	// Looking up past a fixture, at the ceiling beside it.
	const FVector Under = Loaded.Lights.FindRef(Ids[0])->GetComponentLocation() + FVector(40, 40, 0);
	AArchVizPawn* Pawn = LookUp(Test, Viewer, Under);
	TestEqual(TEXT("the prompt looking up"), Pawn->GetPrompt().Label, FString(TEXT("Lights")));
	TestEqual(TEXT("with its value"), Pawn->GetPrompt().Value, FString(TEXT("on")));
	Pawn->Interact();
	TestTrue(TEXT("E"), Pawn->GetStatus().StartsWith(TEXT("Lights off")));
	TestTrue(TEXT("every one off and dark"), Visible(Loaded) == 0 && Glowing(Loaded, Ids, false));
	Pawn->Interact();
	TestTrue(TEXT("and on again"), Visible(Loaded) == Ids.Num() && Glowing(Loaded, Ids, true));
	return true;
}

#endif
