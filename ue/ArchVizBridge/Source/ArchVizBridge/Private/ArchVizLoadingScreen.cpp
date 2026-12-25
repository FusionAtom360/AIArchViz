// SPDX-License-Identifier: MIT

#include "ArchVizLoadingScreen.h"

#include "ArchVizMenuStyle.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/UserInterfaceSettings.h"
#include "Widgets/Layout/SBackgroundBlur.h"
#include "Widgets/Layout/SConstraintCanvas.h"
#include "Widgets/Layout/SDPIScaler.h"
#include "Widgets/SNullWidget.h"
#include "Widgets/SOverlay.h"

using namespace ArchViz::MenuStyle;
using ArchViz::EScreen;

namespace
{
	constexpr uint32 Dark = 0x101010;
	/** How much of the dark is left over the blurred scene (mockup 29). */
	constexpr float OverScene = 0.62f;
	constexpr float BlockWidth = 320;

	/** The top of a line whose baseline the mockups draw at `Baseline`, `Pixels` high. */
	float Top(float Baseline, float Pixels)
	{
		return Baseline - 0.93f * Pixels;
	}

	/**
	 * `Widget` at the mockups' point, which is told from the middle of 1280 by
	 * 720, `Width` wide or as wide as it wants, and as high as it wants.
	 */
	void Place(SConstraintCanvas& Canvas, float X, float Y, float Width, const TSharedRef<SWidget>& Widget)
	{
		const TSharedRef<SBox> Box = SNew(SBox)[ Widget ];
		if (Width > 0)
		{
			Box->SetWidthOverride(Width);
		}
		Canvas.AddSlot()
			.Anchors(FAnchors(0.5f, 0.5f))
			.Alignment(FVector2D::ZeroVector)
			.Offset(FMargin(X - 640, Y - 360, 0, 0))
			.AutoSize(true)
		[
			Box
		];
	}
}

void SArchVizLoading::Construct(const FArguments& Args)
{
	OnReload = Args._OnReload;
	OnQuit = Args._OnQuit;
	ChildSlot
	[
		SNew(SOverlay)
		+ SOverlay::Slot()
		[
			SAssignNew(Blur, SBackgroundBlur)
			.Tag(TEXT("Blur"))
			.BlurStrength_Lambda([this]() { return 9 * Scale * GetTickSpaceGeometry().Scale; })
			[
				SNullWidget::NullWidget
			]
		]
		+ SOverlay::Slot()
		[
			SAssignNew(Back, SImage)
			.Tag(TEXT("Back"))
			.Image(White())
			.ColorAndOpacity_Lambda([this]() {
				return FSlateColor(Color(Dark, Screen.State == EScreen::Settling ? OverScene : 1.0f));
			})
		]
		+ SOverlay::Slot()
		[
			SAssignNew(Scaler, SDPIScaler)
			[
				SAssignNew(Middle, SBox)
			]
		]
	];
	// Known before the first layout where there is a viewport: wrapped text
	// keeps the line height of the scale it was first laid out at.
	if (GEngine && GEngine->GameViewport)
	{
		FVector2D Size = FVector2D::ZeroVector;
		GEngine->GameViewport->GetViewportSize(Size);
		const float Outer = GetDefault<UUserInterfaceSettings>()->GetDPIScaleBasedOnSize(
			FIntPoint(FMath::RoundToInt(Size.X), FMath::RoundToInt(Size.Y)));
		if (Size.Y > 0 && Outer > 0)
		{
			Scale = FMath::Max(1.0f, static_cast<float>(Size.Y / 720)) / Outer;
			Scaler->SetDPIScale(Scale);
		}
	}
	Show(Screen);
}

void SArchVizLoading::Tick(const FGeometry& Geometry, const double Time, const float DeltaTime)
{
	SCompoundWidget::Tick(Geometry, Time, DeltaTime);
	// By its own size, not the viewport's: Unreal's startup shows it too. The
	// viewport's own scale is taken out, as for the menu.
	const float Outer = Geometry.Scale > 0 ? Geometry.Scale : 1;
	const float Now = FMath::Max(1.0f, static_cast<float>(Geometry.GetAbsoluteSize().Y / 720)) / Outer;
	if (Scaler && !FMath::IsNearlyEqual(Now, Scale))
	{
		Scale = Now;
		Scaler->SetDPIScale(Now);
	}
}

void SArchVizLoading::Show(const ArchViz::FScreen& InScreen)
{
	Screen = InScreen;
	if (!Middle)
	{
		return;
	}
	Blur->SetVisibility(Screen.State == EScreen::Settling ? EVisibility::HitTestInvisible : EVisibility::Collapsed);
	const FString Key = FString::Printf(TEXT("%d|%s|%s|%s|%s|%s"), static_cast<int32>(Screen.State), *Screen.Name,
		*ArchViz::StepText(Screen), *ArchViz::CountText(Screen), *Screen.Error, *Screen.Folder);
	if (Key != Made)
	{
		Made = Key;
		Middle->SetContent(Block());
	}
}

TSharedRef<SWidget> SArchVizLoading::Block()
{
	return Screen.State == EScreen::Failed || Screen.State == EScreen::NoPackage ? Trouble() : Progress();
}

TSharedRef<SWidget> SArchVizLoading::Progress()
{
	const TSharedRef<SConstraintCanvas> Out = SNew(SConstraintCanvas);
	// Nothing is known about the package while Unreal starts.
	const FString Title = Screen.State == EScreen::Starting ? FString(TEXT("ArchViz")) : Screen.Name;
	Place(*Out, 480, Top(350, 22), BlockWidth,
		SNew(SBox).Clipping(EWidgetClipping::ClipToBounds)[ Text(Title, Bright, 22, true) ]);
	Out->AddSlot()
		.Anchors(FAnchors(0.5f, 0.5f))
		.Alignment(FVector2D::ZeroVector)
		.Offset(FMargin(480 - 640, 368 - 360, BlockWidth, 2))
	[
		SNew(SImage).Image(White()).ColorAndOpacity(FSlateColor(Color(Rule)))
	];
	Out->AddSlot()
		.Anchors(FAnchors(0.5f, 0.5f))
		.Alignment(FVector2D::ZeroVector)
		.Offset(TAttribute<FMargin>::CreateLambda([this]() {
			return FMargin(480 - 640, 368 - 360, BlockWidth * ArchViz::LineFraction(Screen), 2);
		}))
	[
		SNew(SImage).Tag(TEXT("Line")).Image(White())
	];
	Place(*Out, 480, Top(392, 13), 0, Text(ArchViz::StepText(Screen)));
	Out->AddSlot()
		.Anchors(FAnchors(0.5f, 0.5f))
		.Alignment(FVector2D(1, 0))
		.Offset(FMargin(800 - 640, Top(392, 13) - 360, 0, 0))
		.AutoSize(true)
	[
		Text(ArchViz::CountText(Screen), Muted)
	];
	return Out;
}

TSharedRef<SWidget> SArchVizLoading::Trouble()
{
	const bool bFailed = Screen.State == EScreen::Failed;
	const TSharedRef<SHorizontalBox> Buttons = SNew(SHorizontalBox);
	const auto Button = [](const TCHAR* Named, bool bMain, float Width, TFunction<void()> Act, TSharedRef<SWidget> Inside) {
		return SNew(SBox)
			.WidthOverride(Width)
			[
				SNew(SButton)
				.Tag(FName(Named))
				.ButtonStyle(&ArchViz::MenuStyle::Button(bMain))
				.IsFocusable(false)
				.ContentPadding(0)
				.HAlign(HAlign_Center)
				.VAlign(VAlign_Center)
				.OnClicked_Lambda([Act]() {
					if (Act)
					{
						Act();
					}
					return FReply::Handled();
				})
				[
					Inside
				]
			];
	};
	if (bFailed)
	{
		Buttons->AddSlot().AutoWidth()
		[
			Button(TEXT("Reload"), true, 120, OnReload,
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[ Text(TEXT("Reload"), Bright) ]
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(14, 0, 0, 0)[ Key(TEXT("R")) ])
		];
	}
	Buttons->AddSlot().FillWidth(1);
	Buttons->AddSlot().AutoWidth()
	[
		Button(TEXT("Quit"), false, 106, OnQuit, Text(TEXT("Quit"), Bright))
	];

	const TSharedRef<STextBlock> Reason = bFailed
		? Wrapped(TEXT("Not loaded: ") + Shortened(Screen.Error), ErrorText)
		: Wrapped(TEXT("Start ArchVizHost with a package folder:"), Bright);
	const TSharedRef<STextBlock> Where = Wrapped(
		bFailed ? Screen.Folder : FString(TEXT("-ArchVizPackage=\"C:\\Jobs\\Shop-scene\"")), Muted);
	Where->SetFont(Font(11));
	// Wrapped at the block's width from the first frame, so their height is known.
	for (const TSharedRef<STextBlock>& Line : { Reason, Where })
	{
		Line->SetAutoWrapText(false);
		Line->SetWrapTextAt(BlockWidth);
	}

	const TSharedRef<SConstraintCanvas> Out = SNew(SConstraintCanvas);
	Place(*Out, 480, Top(338, 22), BlockWidth,
		SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SBox).HeightOverride(32.5f).Clipping(EWidgetClipping::ClipToBounds)
			[
				Text(bFailed ? Screen.Name : FString(TEXT("No package")), Bright, 22, true)
			]
		]
		+ SVerticalBox::Slot().AutoHeight()[ Reason ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)[ Where ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 9, 0, 0)
		[
			SNew(SBox).HeightOverride(28)[ Buttons ]
		]);
	return Out;
}

FString SArchVizLoading::Shortened(const FString& Error)
{
	// Hex digits and the dashes of an asset's id.
	const auto Hex = [](TCHAR C) { return (C >= '0' && C <= '9') || (C >= 'a' && C <= 'f') || C == '-'; };
	FString Out;
	for (int32 I = 0; I < Error.Len();)
	{
		int32 End = I;
		while (End < Error.Len() && Hex(Error[End]))
		{
			++End;
		}
		if (End - I >= 16)
		{
			Out += Error.Mid(I, 5) + TEXT("...") + Error.Mid(End - 6, 6);
		}
		else
		{
			End = FMath::Max(End, I + 1);
			Out += Error.Mid(I, End - I);
		}
		I = End;
	}
	return Out;
}

FReply SArchVizLoading::OnKeyDown(const FGeometry&, const FKeyEvent& Event)
{
	if (Screen.State == EScreen::Failed && Event.GetKey() == EKeys::R && !Event.IsRepeat() && OnReload)
	{
		OnReload();
		return FReply::Handled();
	}
	return FReply::Unhandled();
}

FReply SArchVizLoading::OnMouseButtonDown(const FGeometry&, const FPointerEvent&)
{
	// A click beside the buttons leaves the keys here.
	return FReply::Handled().SetUserFocus(AsShared());
}
