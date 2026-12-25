// SPDX-License-Identifier: MIT
// What the eye's ray meets (spec 12.3). The reticle asks ten times a second in
// every scene with a slot (T-600), so what cannot be the answer is skipped.

#include "ArchVizViewer.h"

#include "ArchVizModel.h"
#include "Components/StaticMeshComponent.h"
#include "ProceduralMeshComponent.h"

namespace
{
	/** Triangles under one box. */
	constexpr int32 Run = 128;

	/** The boxes of each section's runs of triangles, in the model's own space. */
	TArray<TArray<FBox>> RunBoxes(const ArchViz::FModel& Model)
	{
		TArray<TArray<FBox>> Out;
		for (const ArchViz::FModelSection& Section : Model.Sections)
		{
			TArray<FBox>& Boxes = Out.AddDefaulted_GetRef();
			for (int32 First = 0; First + 2 < Section.Indices.Num(); First += 3 * Run)
			{
				FBox Box(ForceInit);
				for (int32 I = First; I < FMath::Min(First + 3 * Run, Section.Indices.Num()); ++I)
				{
					Box += FVector(Section.Positions[Section.Indices[I]]);
				}
				// A flat run still has a box a ray can cross.
				Boxes.Add(Box.ExpandBy(0.1));
			}
		}
		return Out;
	}

	/** The distance squared to where the segment meets a model's triangles, or none. */
	TOptional<double> ModelHit(const UStaticMeshComponent& Mesh, const ArchViz::FModel& Model,
		const TArray<TArray<FBox>>& Boxes, const FVector& Start, const FVector& End)
	{
		// The ray is taken to the model once, not every triangle to the world.
		const FTransform Place = Mesh.GetComponentTransform();
		const FVector From = Place.InverseTransformPosition(Start), To = Place.InverseTransformPosition(End);
		TOptional<double> Best;
		for (int32 S = 0; S < Model.Sections.Num(); ++S)
		{
			const ArchViz::FModelSection& Section = Model.Sections[S];
			for (int32 B = 0; B < Boxes[S].Num(); ++B)
			{
				if (!FMath::LineBoxIntersection(Boxes[S][B], From, To, To - From))
				{
					continue;
				}
				for (int32 I = B * 3 * Run; I < (B + 1) * 3 * Run && I + 2 < Section.Indices.Num(); I += 3)
				{
					const auto Corner = [&](int32 K) { return FVector(Section.Positions[Section.Indices[I + K]]); };
					FVector At, Normal;
					if (FMath::SegmentTriangleIntersection(From, To, Corner(0), Corner(1), Corner(2), At, Normal))
					{
						const double Distance = FVector::DistSquared(Start, Place.TransformPosition(At));
						if (!Best || Distance < *Best)
						{
							Best = Distance;
						}
					}
				}
			}
		}
		return Best;
	}
}

FString AArchVizViewer::ElementAt(const FVector& Start, const FVector& End, FString* OutFace) const
{
	// Against the meshes drawn, not the collision, which doors and windows
	// have none of.
	FString Nearest;
	double Best = TNumericLimits<double>::Max();
	FString Face;
	// Whether a mesh's box is crossed and could hold something nearer.
	const auto May = [&](const USceneComponent& Mesh) {
		const FBox Box = Mesh.Bounds.GetBox().ExpandBy(1);
		return Box.ComputeSquaredDistanceToPoint(Start) <= Best &&
			FMath::LineBoxIntersection(Box, Start, End, End - Start);
	};
	// A model file's mesh: the file's own triangles, placed.
	const auto Try = [&](const FString& Id, const UStaticMeshComponent& Model) {
		const ArchViz::FModelSet::FEntry* Entry = Result.Models->FindByMesh(Model.GetStaticMesh());
		if (Entry && May(Model))
		{
			TArray<TArray<FBox>>* Boxes = Parts.Find(&Entry->Model);
			if (!Boxes)
			{
				Boxes = &Parts.Add(&Entry->Model, RunBoxes(Entry->Model));
			}
			const TOptional<double> Hit = ModelHit(Model, Entry->Model, *Boxes, Start, End);
			if (Hit && (*Hit < Best || (*Hit == Best && Id < Nearest)))
			{
				Best = *Hit;
				Nearest = Id;
				Face.Reset();
			}
		}
	};
	// A door's leaves, wherever they have moved to.
	for (const TPair<FString, ArchViz::FPlacedDoor>& Door : Result.Doors)
	{
		for (const UStaticMeshComponent* Leaf : Door.Value.Meshes)
		{
			Try(Door.Key, *Leaf);
		}
	}
	for (const TPair<FString, USceneComponent*>& Pair : Result.Elements)
	{
		if (const UStaticMeshComponent* Model = Cast<UStaticMeshComponent>(Pair.Value))
		{
			Try(Pair.Key, *Model);
			continue;
		}
		UProceduralMeshComponent* Mesh = Cast<UProceduralMeshComponent>(Pair.Value);
		if (!Mesh || !May(*Mesh))
		{
			continue;
		}
		const FVector Origin = Mesh->GetComponentLocation();
		for (int32 S = 0; S < Mesh->GetNumSections(); ++S)
		{
			const FProcMeshSection* Section = Mesh->GetProcMeshSection(S);
			for (int32 I = 0; Section && I + 2 < Section->ProcIndexBuffer.Num(); I += 3)
			{
				const auto Corner = [&](int32 K) {
					return Origin + Section->ProcVertexBuffer[Section->ProcIndexBuffer[I + K]].Position;
				};
				FVector At, Normal;
				if (FMath::SegmentTriangleIntersection(Start, End, Corner(0), Corner(1), Corner(2), At, Normal))
				{
					const double Distance = FVector::DistSquared(Start, At);
					// A tie goes to the lower id, so the answer never depends on order.
					if (Distance < Best || (Distance == Best && Pair.Key < Nearest))
					{
						Best = Distance;
						Nearest = Pair.Key;
						const TArray<FString>* Faces = Result.Faces.Find(Pair.Key);
						Face = Faces && Faces->IsValidIndex(S) ? (*Faces)[S] : FString();
					}
				}
			}
		}
	}
	if (OutFace)
	{
		*OutFace = Face;
	}
	return Nearest;
}
