// SPDX-License-Identifier: MIT
// The menu's Controls tab (mockup 27): the mouse and the keys.

#include "ArchVizMenu.h"

#include "ArchVizMenuSlider.h"
#include "ArchVizMenuStyle.h"
#include "ArchVizSettings.h"

using namespace ArchViz::MenuStyle;

namespace
{
	FString Shown(float Sensitivity)
	{
		return FString::Printf(TEXT("%.1f"), Sensitivity);
	}

	/** A row of keys and what they do, 100 from the left, as the slider above. */
	TSharedRef<SWidget> Keys(std::initializer_list<const TCHAR*> Names, const TCHAR* Does)
	{
		const TSharedRef<SHorizontalBox> Caps = SNew(SHorizontalBox);
		for (const TCHAR* Name : Names)
		{
			// A name starting with a space is a word between the keys, not a key.
			const bool bWord = Name[0] == TEXT(' ');
			Caps->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 4, 0)
			[
				bWord ? TSharedRef<SWidget>(Text(Name + 1, Plain, 11)) : Key(Name)
			];
		}
		return SNew(SBox)
			.HeightOverride(28)
			.VAlign(VAlign_Top)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth()[ SNew(SBox).WidthOverride(100).HeightOverride(18)[ Caps ] ]
				+ SHorizontalBox::Slot().FillWidth(1).VAlign(VAlign_Top)[ Text(Does, Bright) ]
			];
	}
}

TSharedRef<SWidget> SArchVizMenu::ControlsTab()
{
	const TSharedRef<STextBlock> Value = Text(Shown(ArchViz::Sensitivity()), Bright);
	const auto Place = []() { return ArchViz::SliderAt(ArchViz::Sensitivity()); };
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ Heading(TEXT("Mouse"), 36, 14) ]
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SBox)
			.HeightOverride(30)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
				[
					SNew(SBox).WidthOverride(100)[ Text(TEXT("Sensitivity")) ]
				]
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
				[
					Slider(TEXT("Sensitivity"), Place,
						[Value](float At) {
							ArchViz::SetSensitivity(ArchViz::SensitivityAt(At));
							Value->SetText(FText::FromString(Shown(ArchViz::Sensitivity())));
						},
						[]() { ArchViz::SaveSensitivity(); })
				]
				+ SHorizontalBox::Slot().FillWidth(1).HAlign(HAlign_Right).VAlign(VAlign_Center)[ Value ]
			]
		]
		+ SVerticalBox::Slot().AutoHeight()[ Heading(TEXT("Keys"), 43, 7) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("W"), TEXT("A"), TEXT("S"), TEXT("D") }, TEXT("Walk")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("E") }, TEXT("Next option of what you look at")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("Shift"), TEXT("E") }, TEXT("Next option, this light only")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("Q") }, TEXT("Next thing to change on it")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("1"), TEXT(" to"), TEXT("9") }, TEXT("Go to a viewpoint")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("T") }, TEXT("Tap: by date and time, or by direction")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("T") }, TEXT("Hold, move the mouse: move the sun")) ]
		+ SVerticalBox::Slot().AutoHeight()
		[
			Keys({ TEXT("T"), TEXT(" wheel") }, TEXT("Raise the sun, or change the date"))
		]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("T"), TEXT("Backspace") }, TEXT("Default sun")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("P") }, TEXT("Save a screenshot")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("R") }, TEXT("Reload the package")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("Esc") }, TEXT("This menu")) ];
}
