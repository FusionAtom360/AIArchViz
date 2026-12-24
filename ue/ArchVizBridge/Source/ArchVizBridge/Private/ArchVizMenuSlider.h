// SPDX-License-Identifier: MIT
// The mockups' slider and the row that holds one (T-601, T-602, mockups 24 to
// 27): a 3 px line, filled to a round white handle. A held one is drawn blue,
// its handle larger (mockup 25).

#pragma once

#include "ArchVizMenuStyle.h"
#include "Widgets/Input/SSlider.h"
#include "Widgets/SLeafWidget.h"
#include "Widgets/SOverlay.h"

namespace ArchViz::MenuStyle
{
	/** The line and the handle, which the slider over them leaves to be drawn. */
	class SSliderLine : public SLeafWidget
	{
	public:
		SLATE_BEGIN_ARGS(SSliderLine) {}
			SLATE_ATTRIBUTE(float, Value)
		SLATE_END_ARGS()

		void Construct(const FArguments& Args) { Value = Args._Value; }

		void SetHeld(bool bInHeld) { bHeld = bInHeld; }

		virtual FVector2D ComputeDesiredSize(float) const override { return FVector2D(150, 14); }

		virtual int32 OnPaint(const FPaintArgs&, const FGeometry& Geometry, const FSlateRect&,
			FSlateWindowElementList& Elements, int32 Layer, const FWidgetStyle&, bool) const override
		{
			static const FSlateRoundedBoxBrush Small(FLinearColor::White, 6.0f);
			static const FSlateRoundedBoxBrush Large(FLinearColor::White, 7.0f);
			const FVector2D Size = Geometry.GetLocalSize();
			const auto Box = [&](double X, double Width, double Height, const FSlateBrush* Brush, uint32 Rgb) {
				FSlateDrawElement::MakeBox(Elements, ++Layer,
					Geometry.ToPaintGeometry(FVector2f(Width, Height),
						FSlateLayoutTransform(FVector2f(X, (Size.Y - Height) / 2))),
					Brush, ESlateDrawEffect::None, Color(Rgb));
			};
			// The handle travels the width less the 12 of the slider's own.
			const double Middle = 6 + Value.Get() * (Size.X - 12);
			const double Radius = bHeld ? 7 : 6;
			Box(0, Size.X, 3, White(), 0x4a4a4a);
			Box(0, Middle, 3, White(), bHeld ? 0x008cff : Plain);
			Box(Middle - Radius, 2 * Radius, 2 * Radius, bHeld ? &Large : &Small, Bright);
			return Layer;
		}

	private:
		TAttribute<float> Value;
		bool bHeld = false;
	};

	/** A slider that is not seen, over the line that is. */
	inline const FSliderStyle& Unseen()
	{
		static const FSliderStyle Style = []() {
			FSliderStyle Out;
			const FSlateRoundedBoxBrush Thumb(FLinearColor::Transparent, 0.0f, FVector2D(12, 12));
			const FSlateRoundedBoxBrush None(FLinearColor::Transparent, 0.0f, FVector2D(1, 3));
			Out.SetNormalBarImage(None).SetHoveredBarImage(None).SetDisabledBarImage(None);
			Out.SetNormalThumbImage(Thumb).SetHoveredThumbImage(Thumb).SetDisabledThumbImage(Thumb);
			Out.SetBarThickness(3);
			return Out;
		}();
		return Style;
	}

	/**
	 * A slider of 150 by 14, tagged `Tag`, at `Place` (0 to 1). `Set` takes the
	 * value as it moves; `Held` hears it pressed and let go, `Release` that it
	 * was let go.
	 */
	inline TSharedRef<SWidget> Slider(const TCHAR* Tag, TFunction<float()> Place, TFunction<void(float)> Set,
		TFunction<void()> Release, TFunction<void(bool)> Held = nullptr)
	{
		const TAttribute<float> At = TAttribute<float>::CreateLambda(Place);
		const TSharedRef<SSliderLine> Line = SNew(SSliderLine).Value(At);
		const TWeakPtr<SSliderLine> Drawn = Line;
		return SNew(SBox)
			.WidthOverride(150)
			.HeightOverride(14)
			[
				SNew(SOverlay)
				+ SOverlay::Slot()[ Line ]
				+ SOverlay::Slot()
				[
					SNew(SSlider)
					.Tag(Tag)
					.Style(&Unseen())
					.IsFocusable(false)
					.IndentHandle(false)
					.StepSize(0.05f)
					.Value(At)
					.OnValueChanged_Lambda([Set](float Value) { Set(Value); })
					.OnMouseCaptureBegin_Lambda([Drawn, Held]() {
						if (const TSharedPtr<SSliderLine> Under = Drawn.Pin())
						{
							Under->SetHeld(true);
						}
						if (Held)
						{
							Held(true);
						}
					})
					.OnMouseCaptureEnd_Lambda([Drawn, Held, Release]() {
						if (const TSharedPtr<SSliderLine> Under = Drawn.Pin())
						{
							Under->SetHeld(false);
						}
						if (Held)
						{
							Held(false);
						}
						Release();
					})
				]
			];
	}

	/** A row 28 high: a label, the slider from 100, and its value at the right. */
	inline TSharedRef<SWidget> SliderRow(const TCHAR* Label, const TSharedRef<SWidget>& Slider,
		const TSharedRef<SWidget>& Value)
	{
		return SNew(SBox)
			.HeightOverride(28)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
				[
					SNew(SBox).WidthOverride(100)[ Text(Label) ]
				]
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[ Slider ]
				+ SHorizontalBox::Slot().FillWidth(1).HAlign(HAlign_Right).VAlign(VAlign_Center)[ Value ]
			];
	}

	/** A button 24 or 28 high with its name in the middle, filled when selected. */
	inline TSharedRef<SWidget> Choice(const FString& Tag, const FString& Name, bool bSelected, TFunction<void()> Pick,
		float Height = 24)
	{
		return SNew(SBox)
			.HeightOverride(Height)
			[
				SNew(SButton)
				.Tag(FName(*Tag))
				.ButtonStyle(&Button(bSelected))
				.IsFocusable(false)
				.ContentPadding(0)
				.HAlign(HAlign_Center)
				.VAlign(VAlign_Center)
				.Clipping(EWidgetClipping::ClipToBounds)
				.OnClicked_Lambda([Pick]() {
					Pick();
					return FReply::Handled();
				})
				[
					Text(Name, bSelected || Height > 24 ? Bright : Plain)
				]
			];
	}
}
