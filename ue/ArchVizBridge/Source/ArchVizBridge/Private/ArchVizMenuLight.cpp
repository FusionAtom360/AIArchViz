// SPDX-License-Identifier: MIT
// The menu's Light tab (T-602, mockups 22, 24 and 25): the sun that T turns and
// the lamps that E switches. "Date and time" waits for T-603.

#include "ArchVizMenu.h"

#include "ArchVizMenuSlider.h"
#include "ArchVizPawn.h"
#include "ArchVizViewer.h"
#include "Widgets/Layout/SScrollBox.h"

using namespace ArchViz::MenuStyle;

namespace
{
	/** The elevations SetSun holds (T-565). */
	constexpr double SunLowest = -18;
	constexpr double SunSpan = 90 - SunLowest;

	FString Degrees(double Value)
	{
		return FString::Printf(TEXT("%d\u00B0"), FMath::RoundToInt32(Value));
	}

	FString BearingText(double Bearing)
	{
		return Degrees(FMath::RoundToInt32(Bearing) % 360);
	}
}

TSharedRef<SWidget> SArchVizMenu::LightTab()
{
	const TSharedRef<SVerticalBox> Out = SNew(SVerticalBox);
	const AArchVizViewer* Viewer = Pawn->GetViewer();
	if (Viewer && Viewer->HasScene())
	{
		Out->AddSlot().AutoHeight()[ SunSection() ];
		Out->AddSlot().FillHeight(1)[ Lamps() ];
	}
	return Out;
}

TSharedRef<SWidget> SArchVizMenu::SunSection()
{
	const TSharedRef<SVerticalBox> Out = SNew(SVerticalBox);
	Out->AddSlot().AutoHeight()[ Heading(TEXT("Sun"), 36, 14) ];
	const AArchVizViewer* Viewer = Pawn->GetViewer();
	if (!Viewer->HasSun())
	{
		Out->AddSlot().AutoHeight().Padding(0, 4)[ Text(TEXT("Off, no sky (-ArchVizNoSky)"), Bright) ];
		return Out;
	}
	const TSharedRef<STextBlock> Bearing = Text(BearingText(Viewer->Sun().Bearing), Bright);
	const TSharedRef<STextBlock> Elevation = Text(Degrees(Viewer->Sun().Elevation), Bright);
	const TWeakObjectPtr<AArchVizPawn> Player = Pawn;
	const auto Sun = [Player]() {
		const AArchVizViewer* Seen = Player.IsValid() ? Player->GetViewer() : nullptr;
		return Seen ? Seen->Sun() : ArchViz::FSun();
	};
	const auto Held = [this](bool bHeld) { SetAdjusting(bHeld); };
	Out->AddSlot().AutoHeight().Padding(0, 7, 0, 0)
	[
		SliderRow(TEXT("Bearing"),
			Slider(TEXT("Bearing"), [Sun]() { return static_cast<float>(Sun().Bearing / 360); },
				[Player, Sun, Bearing](float At) {
					if (Player.IsValid())
					{
						// 360 is 0: the right end stops short of it.
						Player->SetSun(FMath::Min(FMath::RoundToInt32(At * 360), 359), Sun().Elevation);
						Bearing->SetText(FText::FromString(BearingText(Sun().Bearing)));
					}
				},
				[]() {}, Held),
			Bearing)
	];
	Out->AddSlot().AutoHeight()
	[
		SliderRow(TEXT("Elevation"),
			Slider(TEXT("Elevation"),
				[Sun]() { return static_cast<float>((Sun().Elevation - SunLowest) / SunSpan); },
				[Player, Sun, Elevation](float At) {
					if (Player.IsValid())
					{
						Player->SetSun(Sun().Bearing, FMath::RoundToInt32(SunLowest + At * SunSpan));
						Elevation->SetText(FText::FromString(Degrees(Sun().Elevation)));
					}
				},
				[]() {}, Held),
			Elevation)
	];
	Out->AddSlot().AutoHeight().Padding(0, 8, 0, 0)
	[
		Text(TEXT("Bearing is clockwise from the top of the plan."), Muted, 11)
	];
	Out->AddSlot().AutoHeight().HAlign(HAlign_Left).Padding(0, 13, 0, 0)
	[
		SNew(SBox)
		.WidthOverride(130)
		[
			Choice(TEXT("DefaultSun"), TEXT("Default sun"), false, [this]() {
				Pawn->SunReset();
				Refresh();
			}, 28)
		]
	];
	return Out;
}

TSharedRef<SWidget> SArchVizMenu::Lamps()
{
	const ArchViz::FScene& Scene = Pawn->GetViewer()->Loaded().Scene;
	TArray<const ArchViz::FVariantSlot*> Rooms;
	for (const ArchViz::FVariantSlot& Slot : Scene.VariantSlots)
	{
		if (Slot.Kind == TEXT("lighting"))
		{
			Rooms.Add(&Slot);
		}
	}
	const TSharedRef<SVerticalBox> Out = SNew(SVerticalBox);
	if (Rooms.IsEmpty())
	{
		return Out;
	}
	Out->AddSlot().AutoHeight()[ Heading(TEXT("Lamps"), 46, 24) ];
	if (!Pawn->LampError().IsEmpty())
	{
		Out->AddSlot().AutoHeight().Padding(0, 0, 0, 6)[ Wrapped(Pawn->LampError(), ErrorText) ];
	}
	const TSharedRef<SScrollBox> Rows = SNew(SScrollBox);
	LampList = Rows;
	for (int32 Row = 0; Row < Rooms.Num(); ++Row)
	{
		const ArchViz::FVariantSlot& Slot = *Rooms[Row];
		if (Rooms.Num() > 1)
		{
			// A package older than T-602 names no room.
			const FString Name = Slot.OwnerName.IsEmpty()
				? FString::Printf(TEXT("Room %d"), Row + 1)
				: Slot.OwnerName;
			Rows->AddSlot().Padding(0, 0, 0, 4)[ Text(Name) ];
		}
		// Two presets to a line, as drawn; more go on below.
		for (int32 First = 0; First < Slot.Options.Num(); First += 2)
		{
			const TSharedRef<SHorizontalBox> Line = SNew(SHorizontalBox);
			for (int32 I = First; I < First + 2; ++I)
			{
				const bool bThere = Slot.Options.IsValidIndex(I);
				TSharedRef<SWidget> Cell = SNullWidget::NullWidget;
				if (bThere)
				{
					const FString Option = Slot.Options[I];
					const ArchViz::FLightingPreset* Preset = Scene.LightingPresets.FindByPredicate(
						[&](const ArchViz::FLightingPreset& P) { return P.Id == Option; });
					Cell = Choice(FString::Printf(TEXT("Lamp%d_%d"), Row, I), Preset ? Preset->Name : Option,
						Slot.Selected == Option, [this, Id = Slot.Id, Option]() {
							Pawn->PickLamps(Id, Option);
							Refresh();
						});
				}
				Line->AddSlot().FillWidth(1).Padding(I == First ? 0 : 2, 0, 0, 0)[ Cell ];
			}
			Rows->AddSlot().Padding(0, 0, 0, 2)[ Line ];
		}
		if (Row + 1 < Rooms.Num())
		{
			Rows->AddSlot()[ SNew(SBox).HeightOverride(8) ];
		}
	}
	Rows->SetScrollOffset(LampScrolled);
	Out->AddSlot().FillHeight(1)[ Rows ];
	return Out;
}
