// SPDX-License-Identifier: MIT
// The menu's Display tab (T-602, mockup 26): the picture and the window.

#include "ArchVizMenu.h"

#include "ArchVizDisplay.h"
#include "ArchVizMenuSlider.h"
#include "ArchVizPawn.h"

using namespace ArchViz::MenuStyle;

namespace
{
	FString Percent(float Value)
	{
		return FString::Printf(TEXT("%d%%"), FMath::RoundToInt32(Value));
	}

	FString Across(float Degrees)
	{
		return FString::Printf(TEXT("%d\u00B0"), FMath::RoundToInt32(Degrees));
	}

	/** A label and two choices from 100, of which one is selected. */
	TSharedRef<SWidget> Either(const TCHAR* Label, const TSharedRef<SWidget>& First, const TSharedRef<SWidget>& Second)
	{
		return SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
			[
				SNew(SBox).WidthOverride(100)[ Text(Label) ]
			]
			+ SHorizontalBox::Slot().FillWidth(1)[ First ]
			+ SHorizontalBox::Slot().FillWidth(1).Padding(2, 0, 0, 0)[ Second ];
	}
}

TSharedRef<SWidget> SArchVizMenu::DisplayTab()
{
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ Picture() ]
		+ SVerticalBox::Slot().AutoHeight()[ WindowSection() ];
}

TSharedRef<SWidget> SArchVizMenu::Picture()
{
	const TSharedRef<SHorizontalBox> Levels = SNew(SHorizontalBox);
	const TCHAR* Names[] = { TEXT("Medium"), TEXT("High"), TEXT("Epic"), TEXT("Cinematic") };
	for (int32 I = 0; I < UE_ARRAY_COUNT(Names); ++I)
	{
		const int32 Level = I + 1;
		Levels->AddSlot().FillWidth(1).Padding(I == 0 ? 0 : 2, 0, 0, 0)
		[
			Choice(FString::Printf(TEXT("Quality%d"), Level), Names[I], ArchViz::Quality() == Level,
				[this, Level]() {
					ArchViz::SetQuality(Level);
					ArchViz::SaveDisplay();
					Refresh();
				})
		];
	}
	const TSharedRef<STextBlock> Scale = Text(Percent(ArchViz::RenderScale()), Bright);
	const TSharedRef<STextBlock> Field = Text(Across(ArchViz::FieldOfView()), Bright);
	const TWeakObjectPtr<AArchVizPawn> Player = Pawn;
	const auto Held = [this](bool bHeld) { SetAdjusting(bHeld); };
	const auto Save = []() { ArchViz::SaveDisplay(); };
	constexpr float ScaleSpan = 100 - ArchViz::LeastRenderScale;
	constexpr float FieldSpan = ArchViz::MostFieldOfView - ArchViz::LeastFieldOfView;
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ Heading(TEXT("Picture"), 36, 14) ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 3)[ Text(TEXT("Quality")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Levels ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 12, 0, 0)
		[
			SliderRow(TEXT("Render scale"),
				Slider(TEXT("RenderScale"),
					[]() {
						return FMath::Clamp((ArchViz::RenderScale() - ArchViz::LeastRenderScale) / ScaleSpan, 0.0f, 1.0f);
					},
					[Scale](float At) {
						ArchViz::SetRenderScale(FMath::RoundToInt32(ArchViz::LeastRenderScale + At * ScaleSpan));
						Scale->SetText(FText::FromString(Percent(ArchViz::RenderScale())));
					},
					Save, Held),
				Scale)
		]
		+ SVerticalBox::Slot().AutoHeight()
		[
			SliderRow(TEXT("Field of view"),
				Slider(TEXT("FieldOfView"),
					[]() { return (ArchViz::FieldOfView() - ArchViz::LeastFieldOfView) / FieldSpan; },
					[Player, Field](float At) {
						ArchViz::SetFieldOfView(FMath::RoundToInt32(ArchViz::LeastFieldOfView + At * FieldSpan));
						if (Player.IsValid())
						{
							Player->ApplyFieldOfView();
						}
						Field->SetText(FText::FromString(Across(ArchViz::FieldOfView())));
					},
					Save, Held),
				Field)
		]
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SBox)
			.HeightOverride(36)
			.VAlign(VAlign_Center)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth()
				[
					SNew(SBox).WidthOverride(100)[ Text(TEXT("Frame time")) ]
				]
				+ SHorizontalBox::Slot().FillWidth(1)
				[
					SNew(STextBlock)
					.Font(Font(13))
					.ColorAndOpacity(FSlateColor(Color(Bright)))
					.Text_Lambda([Player]() {
						return FText::FromString(Player.IsValid() ? Player->FrameText() : FString());
					})
				]
			]
		];
}

TSharedRef<SWidget> SArchVizMenu::WindowSection()
{
	const auto Window = [this](bool bFull) {
		ArchViz::SetFullScreen(bFull);
		ArchViz::SaveDisplay();
		Refresh();
		// The window changes on a later frame: read it again then.
		RegisterActiveTimer(0.25f, FWidgetActiveTimerDelegate::CreateLambda([this](double, float) {
			Refresh();
			return EActiveTimerReturnType::Stop;
		}));
	};
	const auto Sync = [this](bool bOn) {
		ArchViz::SetVSync(bOn);
		ArchViz::SaveDisplay();
		Refresh();
	};
	const bool bFull = ArchViz::FullScreen();
	const bool bSync = ArchViz::VSync();
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ Heading(TEXT("Window"), 41, 11) ]
		+ SVerticalBox::Slot().AutoHeight()
		[
			Either(TEXT("Mode"),
				Choice(TEXT("FullScreen"), TEXT("Full screen"), bFull, [Window]() { Window(true); }),
				Choice(TEXT("Window"), TEXT("Window"), !bFull, [Window]() { Window(false); }))
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)
		[
			Either(TEXT("V-Sync"),
				Choice(TEXT("VSyncOn"), TEXT("On"), bSync, [Sync]() { Sync(true); }),
				Choice(TEXT("VSyncOff"), TEXT("Off"), !bSync, [Sync]() { Sync(false); }))
		]
		+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Left).Padding(0, 21, 0, 0)
		[
			SNew(SBox)
			.WidthOverride(130)
			[
				Choice(TEXT("DefaultDisplay"), TEXT("Default display"), false, [this]() {
					ArchViz::DefaultDisplay();
					Pawn->ApplyFieldOfView();
					ArchViz::SaveDisplay();
					Refresh();
				}, 28)
			]
		];
}
