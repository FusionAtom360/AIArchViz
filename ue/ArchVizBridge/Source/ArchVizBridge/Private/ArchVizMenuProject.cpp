// SPDX-License-Identifier: MIT
// The menu's Project tab (mockups 22 and 23): what is loaded, the viewpoints
// and the Proposed values.

#include "ArchVizMenu.h"

#include "ArchVizLoading.h"
#include "ArchVizMenuStyle.h"
#include "ArchVizPawn.h"
#include "ArchVizSettings.h"
#include "ArchVizViewer.h"
#include "Misc/Paths.h"
#include "Widgets/Layout/SScrollBox.h"
#include "Widgets/SNullWidget.h"
#include "Widgets/SOverlay.h"

using namespace ArchViz::MenuStyle;

namespace
{
	/** "1 light", "3 lights". */
	FString Count(int32 N, const TCHAR* One)
	{
		return FString::Printf(TEXT("%d %s%s"), N, One, N == 1 ? TEXT("") : TEXT("s"));
	}

	/** A label and its value, 100 from the left. */
	TSharedRef<SWidget> Row(const TCHAR* Label, const TSharedRef<SWidget>& Value)
	{
		return SNew(SBox)
			.MinDesiredHeight(24)
			.VAlign(VAlign_Center)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth()
				[
					SNew(SBox).WidthOverride(100)[ Text(Label) ]
				]
				+ SHorizontalBox::Slot().FillWidth(1)[ Value ]
			];
	}

	TSharedRef<SWidget> Row(const TCHAR* Label, const FString& Value)
	{
		return Row(Label, Wrapped(Value, Bright));
	}
}

TSharedRef<SWidget> SArchVizMenu::ProjectTab()
{
	const AArchVizViewer* Viewer = Pawn->GetViewer();
	const bool bScene = Viewer && Viewer->HasScene();
	const TSharedRef<SVerticalBox> Out = SNew(SVerticalBox);
	Out->AddSlot().AutoHeight()[ Loaded() ];
	if (!bScene)
	{
		return Out;
	}
	if (Viewer->Loaded().Scene.Bookmarks.Num() > 0)
	{
		Out->AddSlot().AutoHeight()[ GoTo() ];
	}
	Out->AddSlot().FillHeight(1)[ Proposed() ];
	return Out;
}

TSharedRef<SWidget> SArchVizMenu::Loaded()
{
	const AArchVizViewer* Viewer = Pawn->GetViewer();
	const TSharedRef<SVerticalBox> Out = SNew(SVerticalBox);
	Out->AddSlot().AutoHeight()[ Heading(TEXT("Loaded"), 36, 14) ];
	if (!Viewer)
	{
		return Out;
	}
	if (Viewer->HasScene())
	{
		const ArchViz::FScene& Scene = Viewer->Loaded().Scene;
		if (Scene.Storeys.Num() > 0)
		{
			Out->AddSlot().AutoHeight()
			[
				Row(Scene.Storeys.Num() == 1 ? TEXT("Storey") : TEXT("Storeys"),
					FString::Join(Scene.Storeys, TEXT(", ")))
			];
		}
		Out->AddSlot().AutoHeight()
		[
			Row(TEXT("Contents"), FString::Printf(TEXT("%s, %s, %s"), *Count(Scene.Elements.Num(), TEXT("element")),
				*Count(Scene.Lights.Num(), TEXT("light")), *Count(Scene.Materials.Num(), TEXT("material"))))
		];
		Out->AddSlot().AutoHeight()[ Row(TEXT("Written"), ArchViz::WrittenText(Viewer->Written())) ];
	}
	else
	{
		Out->AddSlot().AutoHeight().Padding(0, 4)
		[
			Wrapped(TEXT("Not loaded: ") + Viewer->LoadError(), ErrorText)
		];
	}
	FString Folder = Viewer->Folder();
	FPaths::MakePlatformFilename(Folder);
	Out->AddSlot().AutoHeight()[ Row(TEXT("Folder"), Path(Folder)) ];
	// A reload under way, else what R gave; a scene that never loaded says why
	// above.
	const bool bReloading = Pawn->GetReload() != nullptr;
	if (bReloading)
	{
		Out->AddSlot().AutoHeight().Padding(0, 4, 0, 0)[ ReloadProgress() ];
	}
	const ArchViz::FLine& Result = Pawn->ReloadResult();
	if (!bReloading && Viewer->HasScene() && !Result.Text.IsEmpty())
	{
		Out->AddSlot().AutoHeight().Padding(0, 4, 0, 0)[ Wrapped(Result.Text, Result.bError ? ErrorText : Bright) ];
	}
	const TWeakObjectPtr<AArchVizPawn> Player = Pawn;
	Out->AddSlot().AutoHeight().HAlign(HAlign_Left).Padding(0, 7, 0, 0)
	[
		SNew(SBox)
		.WidthOverride(120)
		.HeightOverride(28)
		// Dimmed while a reload is under way, when R does nothing (mockup 32).
		.RenderOpacity(bReloading ? 0.4f : 1)
		.Visibility(bReloading ? EVisibility::HitTestInvisible : EVisibility::Visible)
		[
			SNew(SButton)
			.Tag(TEXT("Reload"))
			.ButtonStyle(&Button(false))
			.IsFocusable(false)
			.ContentPadding(0)
			.HAlign(HAlign_Center)
			.VAlign(VAlign_Center)
			.OnClicked_Lambda([Player]() {
				if (Player.IsValid())
				{
					Player->ReloadScene();
				}
				return FReply::Handled();
			})
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[ Text(TEXT("Reload"), Bright) ]
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(12, 0, 0, 0)[ Key(TEXT("R")) ]
			]
		]
	];
	return Out;
}

TSharedRef<SWidget> SArchVizMenu::ReloadProgress()
{
	// The texts follow the steps; the tab is not made again for each.
	const TWeakObjectPtr<AArchVizPawn> Player = Pawn;
	const auto Said = [Player](FString (*Of)(const ArchViz::FScreen&)) {
		return TAttribute<FText>::CreateLambda([Player, Of]() {
			const ArchViz::FScreen* Reload = Player.IsValid() ? Player->GetReload() : nullptr;
			return Reload ? FText::FromString(Of(*Reload)) : FText::GetEmpty();
		});
	};
	const auto Fraction = [Player]() {
		const ArchViz::FScreen* Reload = Player.IsValid() ? Player->GetReload() : nullptr;
		return Reload ? ArchViz::LineFraction(*Reload) : 1.0f;
	};
	const auto Live = [](const TAttribute<FText>& What, uint32 Rgb) {
		return SNew(STextBlock).Text(What).Font(Font(13)).ColorAndOpacity(FSlateColor(Color(Rgb)));
	};
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth()
			[
				SNew(SBox).WidthOverride(70)[ Text(TEXT("Reloading"), Bright) ]
			]
			+ SHorizontalBox::Slot().FillWidth(1)[ Live(Said(&ArchViz::StepText), Plain) ]
			+ SHorizontalBox::Slot().AutoWidth()[ Live(Said(&ArchViz::CountText), Muted) ]
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 3, 0, 0)
		[
			SNew(SBox)
			.HeightOverride(2)
			[
				SNew(SOverlay)
				+ SOverlay::Slot()
				[
					SNew(SImage).Image(White()).ColorAndOpacity(FSlateColor(Color(Rule)))
				]
				+ SOverlay::Slot()
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().FillWidth(TAttribute<float>::CreateLambda(Fraction))
					[
						SNew(SImage).Image(White()).ColorAndOpacity(FSlateColor(Color(Bright)))
					]
					+ SHorizontalBox::Slot().FillWidth(
						TAttribute<float>::CreateLambda([Fraction]() { return 1 - Fraction(); }))
					[
						SNullWidget::NullWidget
					]
				]
			]
		];
}

TSharedRef<SWidget> SArchVizMenu::GoTo()
{
	const TArray<ArchViz::FBookmark>& Bookmarks = Pawn->GetViewer()->Loaded().Scene.Bookmarks;
	const TSharedRef<SScrollBox> Rows = SNew(SScrollBox);
	for (int32 I = 0; I < Bookmarks.Num(); ++I)
	{
		const int32 Number = I + 1;
		Rows->AddSlot()
		[
			SNew(SBox)
			.HeightOverride(26)
			.VAlign(VAlign_Top)
			[
				SNew(SButton)
				.Tag(FName(*FString::Printf(TEXT("Go%d"), Number)))
				.ButtonStyle(&Bare())
				.IsFocusable(false)
				.ContentPadding(0)
				.HAlign(HAlign_Fill)
				.OnClicked_Lambda([this, Number]() {
					Go(Number);
					return FReply::Handled();
				})
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().AutoWidth()
					[
						// A tenth viewpoint and on have no key.
						SNew(SBox).WidthOverride(32).HAlign(HAlign_Left)
						[
							Number <= 9 ? Key(FString::FromInt(Number)) : SNullWidget::NullWidget
						]
					]
					+ SHorizontalBox::Slot().FillWidth(1).VAlign(VAlign_Center)
					[
						Text(Bookmarks[I].Name, Bright)
					]
				]
			]
		];
	}
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ Heading(TEXT("Go to"), 42, 14) ]
		// Nine rows; more of them scroll, and leave room for the list below.
		+ SVerticalBox::Slot().AutoHeight()[ SNew(SBox).MaxDesiredHeight(9 * 26)[ Rows ] ];
}

TSharedRef<SWidget> SArchVizMenu::Proposed()
{
	const int32 Lines = Pawn->GetViewer()->Loaded().ProposedLines.Num();
	const TSharedRef<SVerticalBox> Out = SNew(SVerticalBox);
	Out->AddSlot().AutoHeight()
	[
		Heading(FString::Printf(TEXT("Proposed values  %d"), Lines), 42, 10)
	];
	if (Lines == 0)
	{
		Out->AddSlot().AutoHeight()[ Text(TEXT("None. Every value is confirmed."), Bright) ];
		return Out;
	}
	Out->AddSlot().FillHeight(1)[ ProposedRows() ];
	Out->AddSlot().AutoHeight().Padding(0, 6, 0, 10)
	[
		SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ Text(TEXT("Guessed by ArchViz. Confirm them in the app,"), Muted, 11) ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 3, 0, 0)
		[
			Text(TEXT("on the Constraints tab, then export again."), Muted, 11)
		]
	];
	return Out;
}

TSharedRef<SWidget> SArchVizMenu::ProposedRows()
{
	const TArray<ArchViz::FProposedGroup> Groups =
		ArchViz::ProposedGroups(Pawn->GetViewer()->Loaded().ProposedLines);
	const TSharedRef<SScrollBox> Rows = SNew(SScrollBox).Tag(TEXT("Proposed"));
	List = Rows;
	for (int32 I = 0; I < Groups.Num(); ++I)
	{
		const ArchViz::FProposedGroup& Group = Groups[I];
		const bool bOpen = Open.Contains(Group.Subject);
		Rows->AddSlot()
		[
			SNew(SBox)
			.HeightOverride(24)
			[
				SNew(SButton)
				.Tag(FName(*FString::Printf(TEXT("Group%d"), I)))
				.ButtonStyle(&Bare())
				.IsFocusable(false)
				.ContentPadding(0)
				.HAlign(HAlign_Fill)
				.VAlign(VAlign_Center)
				.OnClicked_Lambda([this, Subject = Group.Subject]() {
					if (Open.Remove(Subject) == 0)
					{
						Open.Add(Subject);
					}
					Refresh();
					return FReply::Handled();
				})
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
					[
						SNew(SBox).WidthOverride(16).HAlign(HAlign_Left)[ Arrow(bOpen) ]
					]
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 8, 0)
					[
						SNew(SBox).MinDesiredWidth(76).MaxDesiredWidth(150).Clipping(EWidgetClipping::ClipToBounds)
						[
							Text(Group.Subject, Bright)
						]
					]
					+ SHorizontalBox::Slot().FillWidth(1).VAlign(VAlign_Center)
					[
						SNew(SBox).Clipping(EWidgetClipping::ClipToBounds)[ Text(Group.Kinds) ]
					]
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(8, 0, 0, 0)
					[
						Text(FString::FromInt(Group.Lines.Num()), Amber)
					]
				]
			]
		];
		if (!bOpen)
		{
			continue;
		}
		for (const ArchViz::FProposedLine& Line : Group.Lines)
		{
			Rows->AddSlot().Padding(16, 2, 0, 4)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().FillWidth(1)[ Wrapped(Line.What) ]
				+ SHorizontalBox::Slot().AutoWidth().Padding(8, 0, 0, 0)
				[
					SNew(SBox).MaxDesiredWidth(180)[ Wrapped(Line.Value, Bright) ]
				]
			];
		}
	}
	Rows->SetScrollOffset(Scrolled);
	return Rows;
}
