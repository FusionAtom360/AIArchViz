// SPDX-License-Identifier: MIT
// The menu's Controls tab (mockup 27): the mouse and the keys.

#include "ArchVizMenu.h"

#include "ArchVizMenuStyle.h"
#include "ArchVizSettings.h"
#include "Widgets/Input/SSlider.h"
#include "Widgets/SOverlay.h"

using namespace ArchViz::MenuStyle;

namespace
{
	FString Shown(float Sensitivity)
	{
		return FString::Printf(TEXT("%.1f"), Sensitivity);
	}

	/** A slider as drawn: a 3 px line, lighter up to the round white handle. */
	const FSliderStyle& Handle()
	{
		static const FSliderStyle Style = []() {
			FSliderStyle Out;
			const FSlateRoundedBoxBrush Thumb(FLinearColor::White, 6.0f, FVector2D(12, 12));
			const FSlateRoundedBoxBrush None(FLinearColor::Transparent, 0.0f, FVector2D(1, 3));
			Out.SetNormalBarImage(None).SetHoveredBarImage(None).SetDisabledBarImage(None);
			Out.SetNormalThumbImage(Thumb).SetHoveredThumbImage(Thumb).SetDisabledThumbImage(Thumb);
			Out.SetBarThickness(3);
			return Out;
		}();
		return Style;
	}

	/** The line under the handle: `Value` of it, from the left, is lighter. */
	class SFill : public SLeafWidget
	{
	public:
		SLATE_BEGIN_ARGS(SFill) {}
			SLATE_ATTRIBUTE(float, Value)
		SLATE_END_ARGS()

		void Construct(const FArguments& Args) { Value = Args._Value; }

		virtual FVector2D ComputeDesiredSize(float) const override { return FVector2D(150, 12); }

		virtual int32 OnPaint(const FPaintArgs&, const FGeometry& Geometry, const FSlateRect&,
			FSlateWindowElementList& Elements, int32 Layer, const FWidgetStyle&, bool) const override
		{
			const FVector2D Size = Geometry.GetLocalSize();
			const auto Bar = [&](double Width, uint32 Rgb) {
				FSlateDrawElement::MakeBox(Elements, ++Layer,
					Geometry.ToPaintGeometry(FVector2f(Width, 3), FSlateLayoutTransform(FVector2f(0, (Size.Y - 3) / 2))),
					White(), ESlateDrawEffect::None, Color(Rgb));
			};
			Bar(Size.X, 0x4a4a4a);
			// The handle travels the width less itself.
			Bar(6 + Value.Get() * (Size.X - 12), Plain);
			return Layer;
		}

	private:
		TAttribute<float> Value;
	};

	/** A row of keys and what they do, 112 from the left. */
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
				+ SHorizontalBox::Slot().AutoWidth()[ SNew(SBox).WidthOverride(112).HeightOverride(18)[ Caps ] ]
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
					SNew(SBox)
					.WidthOverride(150)
					.HeightOverride(12)
					[
						SNew(SOverlay)
						+ SOverlay::Slot()[ SNew(SFill).Value_Lambda(Place) ]
						+ SOverlay::Slot()
						[
							SNew(SSlider)
							.Tag(TEXT("Sensitivity"))
							.Style(&Handle())
							.IsFocusable(false)
							.IndentHandle(false)
							.StepSize(0.05f)
							.Value_Lambda(Place)
							.OnValueChanged_Lambda([Value](float At) {
								ArchViz::SetSensitivity(ArchViz::SensitivityAt(At));
								Value->SetText(FText::FromString(Shown(ArchViz::Sensitivity())));
							})
							.OnMouseCaptureEnd_Lambda([]() { ArchViz::SaveSensitivity(); })
						]
					]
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
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("T") }, TEXT("Hold, move the mouse: turn the sun")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("T"), TEXT(" wheel") }, TEXT("Raise or lower the sun")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("T"), TEXT("Backspace") }, TEXT("Default sun")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("P") }, TEXT("Save a screenshot")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("R") }, TEXT("Reload the package")) ]
		+ SVerticalBox::Slot().AutoHeight()[ Keys({ TEXT("Esc") }, TEXT("This menu")) ];
}
