// SPDX-License-Identifier: MIT
// The menu's Light tab (T-602, T-603, mockups 22, 24 and 25): the sun that T
// moves, by date and time or by direction, and the lamps that E switches.

#include "ArchVizMenu.h"

#include "ArchVizMenuSlider.h"
#include "ArchVizPawn.h"
#include "ArchVizSolar.h"
#include "ArchVizViewer.h"
#include "Widgets/Layout/SScrollBox.h"

using namespace ArchViz::MenuStyle;

namespace
{
	/** The elevations SetSun holds (T-565). */
	constexpr double SunLowest = -18;
	constexpr double SunSpan = 90 - SunLowest;
	/** The time slider's range and step, in minutes. */
	constexpr int32 TimeStep = 5;
	constexpr float TimeSpan = 24 * 60 - TimeStep;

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
	const bool bClock = Viewer->SunMode() == ArchViz::ESunMode::Clock;
	const auto Mode = [this](ArchViz::ESunMode Picked) {
		return [this, Picked]() {
			Pawn->SetSunMode(Picked);
			Refresh();
		};
	};
	Out->AddSlot().AutoHeight().Padding(0, 0, 0, 0)
	[
		SNew(SHorizontalBox)
		+ SHorizontalBox::Slot().FillWidth(1)
		[
			Choice(TEXT("SunByDate"), TEXT("Date and time"), bClock, Mode(ArchViz::ESunMode::Clock))
		]
		+ SHorizontalBox::Slot().FillWidth(1).Padding(2, 0, 0, 0)
		[
			Choice(TEXT("SunByDirection"), TEXT("Direction"), !bClock, Mode(ArchViz::ESunMode::Direction))
		]
	];
	Out->AddSlot().AutoHeight()[ bClock ? ByDate() : ByDirection() ];
	return Out;
}

TSharedRef<SWidget> SArchVizMenu::ByDate()
{
	const TSharedRef<SVerticalBox> Out = SNew(SVerticalBox);
	const AArchVizViewer* Viewer = Pawn->GetViewer();
	if (!Viewer->HasSite())
	{
		Out->AddSlot().AutoHeight().Padding(0, 18, 0, 0)[ Wrapped(TEXT("This project has no site."), Bright) ];
		Out->AddSlot().AutoHeight().Padding(0, 6, 0, 0)
		[
			Wrapped(TEXT("Set the location and north in the app, on the Project tab, then export again."))
		];
		return Out;
	}
	const ArchViz::FSite& Site = *Viewer->Loaded().Scene.Site;
	const TSharedRef<STextBlock> Date = Text(ArchViz::DateText(Viewer->ClockDay()), Bright);
	const TSharedRef<STextBlock> Time = Text(ArchViz::TimeText(Viewer->ClockMinutes()), Bright);
	const auto SunText = [](const ArchViz::FSun& Sun) {
		return FString::Printf(TEXT("bearing %s, elevation %s"), *BearingText(Sun.Bearing), *Degrees(Sun.Elevation));
	};
	const TSharedRef<STextBlock> Sun = Text(SunText(Viewer->ClockSun()));
	const TWeakObjectPtr<AArchVizPawn> Player = Pawn;
	const auto Seen = [Player]() { return Player.IsValid() ? Player->GetViewer() : nullptr; };
	const auto Show = [Seen, Date, Time, Sun, SunText]() {
		if (const AArchVizViewer* Now = Seen())
		{
			Date->SetText(FText::FromString(ArchViz::DateText(Now->ClockDay())));
			Time->SetText(FText::FromString(ArchViz::TimeText(Now->ClockMinutes())));
			Sun->SetText(FText::FromString(SunText(Now->ClockSun())));
		}
	};
	const auto Held = [this](bool bHeld) { SetAdjusting(bHeld); };
	Out->AddSlot().AutoHeight().Padding(0, 16, 0, 0)
	[
		SliderRow(TEXT("Date"),
			Slider(TEXT("Date"),
				[Seen]() { return Seen() ? Seen()->ClockDay() / 364.0f : 0.0f; },
				[Player, Seen, Show](float At) {
					if (Player.IsValid() && Seen())
					{
						Player->SetClock(FMath::RoundToInt32(At * 364), Seen()->ClockMinutes());
						Show();
					}
				},
				[]() {}, Held),
			Date)
	];
	Out->AddSlot().AutoHeight()
	[
		SliderRow(TEXT("Time"),
			Slider(TEXT("Time"),
				[Seen]() { return Seen() ? static_cast<float>(Seen()->ClockMinutes() / TimeSpan) : 0.0f; },
				[Player, Seen, Show](float At) {
					if (Player.IsValid() && Seen())
					{
						const int32 Step = FMath::RoundToInt32(At * TimeSpan / TimeStep);
						Player->SetClock(Seen()->ClockDay(), Step * TimeStep);
						Show();
					}
				},
				[]() {}, Held),
			Time)
	];
	const auto Row = [](const TCHAR* Label, const TSharedRef<SWidget>& Value) {
		return SNew(SBox)
			.HeightOverride(24)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
				[
					SNew(SBox).WidthOverride(100)[ Text(Label) ]
				]
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[ Value ]
			];
	};
	Out->AddSlot().AutoHeight().Padding(0, 8, 0, 0)[ Row(TEXT("Site"), Text(ArchViz::SiteText(Site))) ];
	Out->AddSlot().AutoHeight()[ Row(TEXT("Sun"), Sun) ];
	Out->AddSlot().AutoHeight().HAlign(HAlign_Left).Padding(0, 6, 0, 0)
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

TSharedRef<SWidget> SArchVizMenu::ByDirection()
{
	const TSharedRef<SVerticalBox> Out = SNew(SVerticalBox);
	const AArchVizViewer* Viewer = Pawn->GetViewer();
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
