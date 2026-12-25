// SPDX-License-Identifier: MIT
// The screen before walking (T-605, mockups 28 to 30): a dark screen with one
// block in the middle, or, while the light settles, that block over the blurred
// scene. Sizes are the mockups' pixels, scaled from 720 lines up.

#pragma once

#include "ArchVizLoading.h"
#include "CoreMinimal.h"
#include "Widgets/SCompoundWidget.h"

class SBox;
class SDPIScaler;

class ARCHVIZBRIDGE_API SArchVizLoading : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SArchVizLoading) {}
		/** R or Reload, and Quit, on a failed load; Quit without a package. */
		SLATE_ARGUMENT(TFunction<void()>, OnReload)
		SLATE_ARGUMENT(TFunction<void()>, OnQuit)
	SLATE_END_ARGS()

	void Construct(const FArguments& Args);

	/** Draws this from now on. */
	void Show(const ArchViz::FScreen& InScreen);

	/** The error as drawn: a long hash in a file name is cut in the middle. */
	static FString Shortened(const FString& Error);

	virtual bool SupportsKeyboardFocus() const override { return true; }
	virtual FReply OnKeyDown(const FGeometry& Geometry, const FKeyEvent& Event) override;
	virtual FReply OnMouseButtonDown(const FGeometry& Geometry, const FPointerEvent& Event) override;
	virtual void Tick(const FGeometry& Geometry, const double Time, const float DeltaTime) override;

private:
	TSharedRef<SWidget> Block();
	TSharedRef<SWidget> Progress();
	TSharedRef<SWidget> Trouble();

	/** How large a pixel of the mockups is drawn, as the last tick found it. */
	float Scale = 1;
	TSharedPtr<SDPIScaler> Scaler;

	ArchViz::FScreen Screen;
	TFunction<void()> OnReload;
	TFunction<void()> OnQuit;
	TSharedPtr<SWidget> Blur;
	TSharedPtr<SWidget> Back;
	TSharedPtr<SBox> Middle;
	/** What the block on screen was made of, so it is made again only when that changes. */
	FString Made;
};
