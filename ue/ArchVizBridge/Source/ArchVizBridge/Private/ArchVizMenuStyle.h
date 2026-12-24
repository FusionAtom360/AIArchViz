// SPDX-License-Identifier: MIT
// The mockups' colors, type and repeated parts (T-601, mockups 22 to 27).

#pragma once

#include "Brushes/SlateColorBrush.h"
#include "Brushes/SlateRoundedBoxBrush.h"
#include "CoreMinimal.h"
#include "Internationalization/BreakIterator.h"
#include "Styling/CoreStyle.h"
#include "Styling/SlateTypes.h"
#include "Widgets/Images/SImage.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/Text/STextBlock.h"

namespace ArchViz::MenuStyle
{
	inline FLinearColor Color(uint32 Rgb, float Alpha = 1)
	{
		FLinearColor Out = FLinearColor::FromSRGBColor(FColor((Rgb >> 16) & 255, (Rgb >> 8) & 255, Rgb & 255));
		Out.A = Alpha;
		return Out;
	}

	constexpr uint32 Bright = 0xffffff;
	constexpr uint32 Plain = 0xb4b4b4;
	constexpr uint32 Muted = 0x909090;
	constexpr uint32 Amber = 0xd77d00;
	constexpr uint32 ErrorText = 0xff6b6b;
	constexpr uint32 Rule = 0x3a3a3a;

	/** The engine's Roboto, `Pixels` high as the mockups write it. */
	inline FSlateFontInfo Font(float Pixels, bool bBold = false)
	{
		// Slate's sizes are points at 96 dots an inch.
		return FCoreStyle::GetDefaultFontStyle(bBold ? "Bold" : "Regular", Pixels * 0.75f);
	}

	inline TSharedRef<STextBlock> Text(const FString& What, uint32 Rgb = Plain, float Pixels = 13, bool bBold = false)
	{
		return SNew(STextBlock)
			.Text(FText::FromString(What))
			.Font(Font(Pixels, bBold))
			.ColorAndOpacity(FSlateColor(Color(Rgb)));
	}

	/** Text too long for its line goes on in the next, broken anywhere if it must. */
	inline TSharedRef<STextBlock> Wrapped(const FString& What, uint32 Rgb = Plain)
	{
		TSharedRef<STextBlock> Out = Text(What, Rgb);
		Out->SetAutoWrapText(true);
		Out->SetWrappingPolicy(ETextWrappingPolicy::AllowPerCharacterWrapping);
		return Out;
	}

	/** A path: each line is filled, whatever it breaks. */
	inline TSharedRef<STextBlock> Path(const FString& What)
	{
		return SNew(STextBlock)
			.Text(FText::FromString(What))
			.Font(Font(13))
			.ColorAndOpacity(FSlateColor(Color(Bright)))
			.AutoWrapText(true)
			.LineBreakPolicy(FBreakIterator::CreateCharacterBoundaryIterator());
	}

	/** The arrow of a group, the engine's own: its Roboto has no such character. */
	inline TSharedRef<SWidget> Arrow(bool bOpen)
	{
		return SNew(SBox)
			.WidthOverride(10)
			.HeightOverride(10)
			[
				SNew(SImage)
				.Image(FCoreStyle::Get().GetBrush(bOpen ? "TreeArrow_Expanded" : "TreeArrow_Collapsed"))
				.ColorAndOpacity(FSlateColor(Color(Muted)))
			];
	}

	inline const FSlateBrush* White()
	{
		static const FSlateColorBrush Brush(FLinearColor::White);
		return &Brush;
	}

	/** A box of one color with 2 px corners. */
	inline const FButtonStyle& Button(bool bSelected)
	{
		static const auto Make = [](uint32 Rest, uint32 Over) {
			FButtonStyle Out;
			Out.SetNormal(FSlateRoundedBoxBrush(Color(Rest), 2.0f));
			Out.SetHovered(FSlateRoundedBoxBrush(Color(Over), 2.0f));
			Out.SetPressed(FSlateRoundedBoxBrush(Color(Rest), 2.0f));
			Out.SetNormalPadding(FMargin(0));
			Out.SetPressedPadding(FMargin(0));
			return Out;
		};
		static const FButtonStyle Selected = Make(0x005c80, 0x006e99);
		static const FButtonStyle Other = Make(0x3c3c3c, 0x4a4a4a);
		return bSelected ? Selected : Other;
	}

	/** A button with no box: a tab not selected, a viewpoint, a group's row. */
	inline const FButtonStyle& Bare()
	{
		static const FButtonStyle Out = []() {
			FButtonStyle Style;
			Style.SetNormal(FSlateRoundedBoxBrush(FLinearColor::Transparent, 2.0f));
			Style.SetHovered(FSlateRoundedBoxBrush(Color(0xffffff, 0.06f), 2.0f));
			Style.SetPressed(FSlateRoundedBoxBrush(Color(0xffffff, 0.1f), 2.0f));
			Style.SetNormalPadding(FMargin(0));
			Style.SetPressedPadding(FMargin(0));
			return Style;
		}();
		return Out;
	}

	/** A key's name in its outline, 18 high and at least 20 wide. */
	inline TSharedRef<SWidget> Key(const FString& Name)
	{
		static const FSlateRoundedBoxBrush Outline(FLinearColor::Transparent, 2.0f, Color(Muted), 1.0f);
		return SNew(SBox)
			.HeightOverride(18)
			.MinDesiredWidth(20)
			[
				SNew(SBorder)
				.BorderImage(&Outline)
				.Padding(FMargin(5, 0))
				.HAlign(HAlign_Center)
				.VAlign(VAlign_Center)
				[
					Text(Name, Bright, 11)
				]
			];
	}

	inline TSharedRef<SWidget> Line()
	{
		return SNew(SBox)
			.HeightOverride(1)
			[
				SNew(SImage).Image(White()).ColorAndOpacity(FSlateColor(Color(Rule)))
			];
	}

	/** A small heading with a rule after it, `Above` below the block before. */
	inline TSharedRef<SWidget> Heading(const FString& Title, float Height, float Above)
	{
		return SNew(SBox)
			.HeightOverride(Height)
			.Padding(FMargin(0, Above, 0, 0))
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[ Text(Title, Muted, 11) ]
				+ SHorizontalBox::Slot().FillWidth(1).VAlign(VAlign_Center).Padding(8, 0, 0, 0)[ Line() ]
			];
	}
}
