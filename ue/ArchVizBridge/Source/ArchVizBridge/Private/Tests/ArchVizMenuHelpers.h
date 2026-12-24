// SPDX-License-Identifier: MIT
// What the menu tests share (T-601): a package with something for every part
// of the menu, and a way to read and click its widgets.

#pragma once

#include "ArchVizInteractionHelpers.h"

#if WITH_DEV_AUTOMATION_TESTS

#include "Components/InputComponent.h"
#include "Input/Events.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/SWidget.h"
#include "Widgets/Text/STextBlock.h"

namespace ArchViz::Tests::Menu
{
	using namespace ArchViz::Tests::Interaction;

	/**
	 * A wall with a material slot, a Generated item with an IES light, two
	 * materials of which one is Generated and one has a texture that is not
	 * there, three Proposed items and two viewpoints.
	 */
	inline FString MenuScene()
	{
		const FString Elements = Element(TEXT("wall"), 0, TEXT("\"kind\":\"wall\",\"label\":\"W-001\"")) + TEXT(",") +
			Element(TEXT("eq"), 10,
				TEXT("\"kind\":\"occurrence\",\"label\":\"EQ-002\",\"occurrence\":{\"fidelity\":\"generated\"}"));
		return FString::Printf(
			TEXT("{\"schema_version\":1,\"unit\":\"nanometer\",\"coordinate_system\":{\"handedness\":\"right\"},")
			TEXT("\"project\":{\"id\":\"p\",\"name\":\"L-room\"},")
			TEXT("\"storeys\":[{\"id\":\"ground\",\"name\":\"Ground\",\"elevation\":0}],\"fiducials\":[],")
			TEXT("\"elements\":[%s],\"variant_slots\":[%s],")
			TEXT("\"lights\":[{\"id\":\"eq\",\"kind\":\"spot\",\"lumens\":800,\"kelvin\":3500,")
			TEXT("\"position\":[0,0,2000000000],\"ies\":{\"asset\":\"a\",\"content_hash\":\"sha256:b\"}}],")
			TEXT("\"materials\":[")
			TEXT("{\"id\":\"m1\",\"name\":\"Made\",\"fidelity\":\"generated\",\"base_color\":[1,2,3],")
			TEXT("\"roughness\":500,\"metallic\":0,\"tile_size\":null},")
			TEXT("{\"id\":\"m2\",\"name\":\"Gone\",\"fidelity\":\"library\",\"base_color\":[1,2,3],")
			TEXT("\"roughness\":500,\"metallic\":0,\"tile_size\":null,")
			TEXT("\"textures\":{\"base_color\":\"textures/none.png\"}}],")
			TEXT("\"proposed_items\":[")
			TEXT("{\"collection\":\"slabs\",\"entity\":\"s\",\"label\":null,\"field\":\"/elevation\",")
			TEXT("\"proposed_display\":\"0'-0\\\"\"},")
			TEXT("{\"collection\":\"occurrences\",\"entity\":\"eq\",\"label\":\"EQ-002\",")
			TEXT("\"field\":\"/clearance/back\",\"proposed_display\":\"0'-6\\\"\"},")
			TEXT("{\"collection\":\"occurrences\",\"entity\":\"eq\",\"label\":\"EQ-002\",")
			TEXT("\"field\":\"/light/lumens\",\"proposed_display\":null}],")
			TEXT("\"camera_bookmarks\":[")
			TEXT("{\"id\":\"b1\",\"name\":\"North arm\",\"storey\":\"ground\",\"x\":5000000000,\"y\":6000000000,")
			TEXT("\"z\":1600000000,\"heading_millidegrees\":0},")
			TEXT("{\"id\":\"b2\",\"name\":\"Entry\",\"storey\":\"ground\",\"x\":1000000000,\"y\":2000000000,")
			TEXT("\"z\":1600000000,\"heading_millidegrees\":90000}],")
			TEXT("\"default_walk_start\":null}"),
			*Elements, *Slot(TEXT("s1"), TEXT("wall"), TEXT("material"), TEXT("\"m1\",\"m2\""), TEXT("m1")));
	}

	inline void Walk(const TSharedRef<SWidget>& Widget, TFunctionRef<void(const TSharedRef<SWidget>&)> Visit)
	{
		Visit(Widget);
		FChildren* Children = Widget->GetChildren();
		for (int32 I = 0; Children && I < Children->Num(); ++I)
		{
			Walk(Children->GetChildAt(I), Visit);
		}
	}

	/** Every text the menu shows, one to a line. */
	inline FString Texts(const AArchVizPawn& Pawn)
	{
		FString Out = TEXT("\n");
		if (Pawn.GetMenu())
		{
			Walk(Pawn.GetMenu().ToSharedRef(), [&](const TSharedRef<SWidget>& Widget) {
				if (Widget->GetType() == FName(TEXT("STextBlock")))
				{
					Out += StaticCastSharedRef<STextBlock>(Widget)->GetText().ToString() + TEXT("\n");
				}
			});
		}
		return Out;
	}

	/** Whether one of the menu's texts is `Text`. */
	inline bool Shows(const AArchVizPawn& Pawn, const FString& Text)
	{
		return Texts(Pawn).Contains(TEXT("\n") + Text + TEXT("\n"), ESearchCase::CaseSensitive);
	}

	inline TSharedPtr<SWidget> Tagged(const AArchVizPawn& Pawn, const FString& Tag)
	{
		TSharedPtr<SWidget> Out;
		if (Pawn.GetMenu())
		{
			Walk(Pawn.GetMenu().ToSharedRef(), [&](const TSharedRef<SWidget>& Widget) {
				if (Widget->GetTag() == FName(*Tag))
				{
					Out = Widget;
				}
			});
		}
		return Out;
	}

	/** Clicks the button tagged `Tag`; false when there is none. */
	inline bool Click(const AArchVizPawn& Pawn, const FString& Tag)
	{
		const TSharedPtr<SWidget> Found = Tagged(Pawn, Tag);
		if (!Found)
		{
			return false;
		}
		StaticCastSharedPtr<SButton>(Found)->SimulateClick();
		return true;
	}

	/** A key pressed while the menu has the keyboard. */
	inline void Press(const AArchVizPawn& Pawn, const FKey& Key)
	{
		const TSharedPtr<SWidget> Menu = Pawn.GetMenu();
		if (Menu)
		{
			Menu->OnKeyDown(FGeometry(), FKeyEvent(Key, FModifierKeysState(), 0, false, 0, 0));
		}
	}
}

#endif
